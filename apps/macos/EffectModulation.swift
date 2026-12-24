import SwiftUI

struct EffectModulation: View {
    private static let connectionWidth = EffectLayout.stripWidth
    private static let rowHeight = UnitStyle.rowPitch
    private static let gap = UnitStyle.stripGap

    let state: [String: EffectValue]
    let accent: Color
    let railColor: Color
    let background: Color
    let border: Color
    let editable: Bool
    let editPending: Bool
    let movePending: Bool
    let projectRevision: UInt64
    let sidechainPlayback: SoundDeskPlayback
    var monitorSidechain = true
    let load: () async -> ParameterModulation?
    let liveEdit: EffectKnobEdit<ModulationEdit>
    let edit: (ModulationEdit) -> Void

    private struct LoadContext: Equatable {
        let revision: UInt64
        let state: [String: EffectValue]
    }

    @State private var model = ParameterModulation()
    @State private var drag: EffectStripDragPreview?
    @State private var dragOrder: [UUID] = []
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var acceptsEdits: Bool { editable && !editPending }

    private var routes: [ParameterModulation.Route] {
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
                .frame(width: 2, height: UnitStyle.unitHeight)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            HStack(spacing: Self.gap) {
                if !routes.isEmpty { connections(routes) }
                UnitAddStrip(title: "Add Modulation") {
                    guard !model.destinations.isEmpty else { return }
                    submit(.init(operation: .add))
                }
                .disabled(model.destinations.isEmpty)
                .allowsHitTesting(!editPending)
            }
            .padding(UnitStyle.inset)
        }
        .controlSize(.small)
        .disabled(!editable)
        .task(id: LoadContext(revision: projectRevision, state: state)) {
            if let latest = await load(), !Task.isCancelled { model = latest }
        }
    }

    private func connections(_ routes: [ParameterModulation.Route]) -> some View {
        let ids = routes.map(\.id)
        let layout = EffectStripDragLayout(widths: routes.map {
            Self.connectionWidth + ($0.sidechain == nil ? 0 : Self.gap + SidechainControls.width)
        }, gap: Self.gap)
        let orderMatches = dragOrder == ids
        let active = orderMatches && (drag?.held == true || movePending) ? drag : nil
        return HStack(spacing: Self.gap) {
            ForEach(Array(routes.enumerated()), id: \.element.id) { index, route in
                HStack(spacing: Self.gap) {
                    connection(route, index: index)
                    if let sidechain = route.sidechain, let source = route.track {
                        SidechainControls(route: route.id, source: source, settings: sidechain, background: background,
                                                  accent: accent, railColor: railColor, playback: sidechainPlayback,
                                                  live: monitorSidechain && model.sources.contains { $0.track == source && $0.available != false },
                                                  editable: editable,
                                                  liveEdit: liveEdit.map { .init(operation: .sidechain, id: route.id, settings: $0) }) {
                            edit(.init(operation: .sidechain, id: route.id, settings: $0))
                        }
                    }
                }
                .effectStripOffset(active, index: index, layout: layout, animate: !reduceMotion && orderMatches)
                .contextMenu {
                    Button("Move Modulation Left") { move(route.id, from: index, to: index - 1) }
                        .disabled(index == 0)
                    Button("Move Modulation Right") { move(route.id, from: index, to: index + 1) }
                        .disabled(index + 1 == routes.count)
                    Divider()
                    Button("Duplicate Modulation") { submit(.init(operation: .duplicate, id: route.id)) }
                    Button("Remove Modulation", role: .destructive) { submit(.init(operation: .remove, id: route.id)) }
                }
            }
        }
        .effectStripMonitor(enabled: acceptsEdits, strips: ids, layout: layout) { preview in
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

    private func connection(_ route: ParameterModulation.Route, index: Int) -> some View {
        let destination = model.destinations.first { $0.destination == route.destination }
        let title = "Mod \(index + 1)"
        let amount = ModulationAmount(parameter: route.parameter, limit: destination?.limit ?? 1)
        return VStack(spacing: 0) {
            ModulationSelector(title: "Source", value: sourceLabel(route)) { sourceMenu(route) }
                .allowsHitTesting(!editPending)
            ModulationSelector(title: "Destination", value: destination.map { label($0.group, $0.label) } ?? "Unavailable") {
                destinationMenu(route)
            }
            .allowsHitTesting(!editPending)
            EffectNumber(name: "Amount", value: route.amount, spec: amount.knob,
                                 accent: accent, railColor: railColor, readout: .modulationAmount(amount),
                                 stripControl: true,
                                 liveEdit: liveEdit.map { .init(operation: .amount, id: route.id, amount: $0) }) {
                submit(.init(operation: .amount, id: route.id, amount: $0))
            }
            .frame(height: Self.rowHeight, alignment: .top)
            .disabled(destination == nil)
            Spacer(minLength: 0)
            HStack(spacing: 7) {
                StripPowerButton(title: title, enabled: route.enabled) {
                    submit(.init(operation: .power, id: route.id, enabled: !route.enabled))
                }
                .allowsHitTesting(!editPending)
                .stripDragControl()
                StripLabel(title: title, active: route.enabled)
            }
            .stripFooter()
        }
        .padding(.horizontal, 8)
        .padding(.top, 8)
        .stripSurface(width: Self.connectionWidth, background: background)
    }

    @ViewBuilder private func sourceMenu(_ route: ParameterModulation.Route) -> some View {
        Button("None") { submit(.init(operation: .source, id: route.id)) }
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

    @ViewBuilder private func sourceGroups(_ choices: [ParameterModulation.Source], route: ParameterModulation.Route) -> some View {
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

    private func sourceButton(_ source: ParameterModulation.Source, title: String,
                              route: ParameterModulation.Route) -> some View {
        Button(title) {
            submit(.init(operation: .source, id: route.id, source: source.source, track: source.track))
        }
        .disabled(source.available == false)
    }

    @ViewBuilder private func destinationMenu(_ route: ParameterModulation.Route) -> some View {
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

    private func destinationButton(_ choice: ParameterModulation.Choice, route: ParameterModulation.Route) -> some View {
        Button(choice.label) {
            submit(.init(operation: .assign, id: route.id, destination: choice.destination))
        }
    }

    private func submit(_ request: ModulationEdit) {
        guard acceptsEdits else { return }
        edit(request)
    }

    private func sourceLabel(_ route: ParameterModulation.Route) -> String {
        if let source = model.sources.first(where: { $0.source == route.source && $0.track == route.track }) {
            if let beat = source.beat, let parent = model.sources.first(where: { $0.track == beat }) {
                return source.track == beat ? label(parent.label, "All") : label(source.label, parent.label)
            }
            return label(source.group, source.label)
        }
        return route.source == nil && route.track == nil ? "None" : "Unavailable"
    }

    private func sourceKey(_ source: ParameterModulation.Source) -> String { source.groupId?.uuidString ?? source.group }

    private func label(_ group: String?, _ item: String) -> String { group.map { "\($0) · \(item)" } ?? item }

    private func move(_ id: UUID, from source: Int, to target: Int) {
        let routes = routes
        guard acceptsEdits, source != target, routes.indices.contains(target) else { return }
        let boundary = target > source ? target + 1 : target
        let before = routes.indices.contains(boundary) ? routes[boundary].id : nil
        edit(.init(operation: .move, id: id, before: before))
    }
}

struct ModulationSelector<Content: View>: View {
    let title: String
    let value: String
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(spacing: 4) {
            Text(title).font(.system(size: 11)).foregroundStyle(.secondary)
            UnitMenu(title: title, value: value, content: content)
                .stripDragControl()
        }
        .frame(maxWidth: .infinity)
        .frame(height: UnitStyle.rowPitch, alignment: .top)
    }
}
