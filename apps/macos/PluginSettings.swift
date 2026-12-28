import SwiftUI

#if os(macOS)
struct PluginSettings: View {
    struct Status: Decodable, Equatable {
        struct Folder: Codable, Hashable {
            let format: String
            let path: String
        }

        struct Entry: Decodable, Equatable {
            let candidate: Folder
            let present: Bool
            let plugins: [Plugin]
            let state: ScanState

            struct ScanState: Decodable, Equatable {
                let status: String
                let reason: String?
            }

            struct Plugin: Decodable, Equatable {
                let name: String
            }
        }

        let running: Bool
        let notice: String?
        let roots: [Folder]
        let defaults: [Folder]
        let entries: [Entry]
    }

    @State private var status: Status?
    @State private var folderError: String?

    var body: some View {
        Form {
            Section("Scan") {
                HStack {
                    Button("Scan") { timeline_plugins_scan(0) }
                    Button("Rescan All") { timeline_plugins_scan(1) }
                    Button("Retry Failed") { timeline_plugins_scan(2) }
                }
                .disabled(status?.running == true)
                if status?.running == true {
                    HStack {
                        ProgressView().controlSize(.small)
                        Text("Scanning plug-ins…")
                        Spacer()
                        Button("Cancel") { timeline_plugins_scan(3) }
                    }
                }
                if let notice = status?.notice {
                    Text(notice).foregroundStyle(.secondary).textSelection(.enabled)
                }
            }
            Section("Search folders") {
                ForEach(status?.roots ?? [], id: \.self) { folder in
                    LabeledContent(folder.format.uppercased()) {
                        Text(folder.path).lineLimit(1).help(folder.path)
                        if status?.defaults.contains(folder) == false {
                            Button("Remove", systemImage: "minus.circle") {
                                save(customFolders.filter { $0 != folder })
                            }
                            .labelStyle(.iconOnly).disabled(status?.running == true)
                        }
                    }
                }
                Menu("Add Search Folder") {
                    Button("VST3 Folder…") { Task { await chooseFolder("vst3") } }
                    Button("CLAP Folder…") { Task { await chooseFolder("clap") } }
                }
                .disabled(status == nil || status?.running == true)
                if let folderError { Text(folderError).foregroundStyle(.secondary) }
            }
            if let entries = status?.entries, !entries.isEmpty {
                Self.detectedPlugins(entries)
            }
        }
        .formStyle(.grouped)
        .tint(.primary)
        .task {
            while !Task.isCancelled {
                refresh()
                try? await Task.sleep(for: .milliseconds(250))
            }
        }
    }

    static func detectedPlugins(_ entries: [Status.Entry]) -> some View {
        Section("Detected plug-ins") {
            ForEach(entries.filter(\.present), id: \.candidate) { entry in
                LabeledContent(URL(filePath: entry.candidate.path).lastPathComponent) {
                    if let reason = entry.state.reason {
                        Image(systemName: "questionmark.circle")
                            .foregroundStyle(.secondary)
                            .help(reason)
                            .accessibilityLabel("Plug-in scan error")
                            .accessibilityValue(reason)
                    } else {
                        Text(entry.plugins.isEmpty ? entry.state.status.capitalized
                             : entry.plugins.map(\.name).joined(separator: ", "))
                    }
                }
            }
        }
    }

    private var customFolders: [Status.Folder] {
        guard let status else { return [] }
        return status.roots.filter { !status.defaults.contains($0) }
    }

    private func chooseFolder(_ format: String) async {
        let panel = NSOpenPanel()
        panel.title = "Add \(format.uppercased()) Search Folder"
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        guard await panel.begin() == .OK, let url = panel.url else { return }
        let folder = Status.Folder(format: format, path: url.path)
        guard status?.roots.contains(folder) == false else { return }
        save(customFolders + [folder])
    }

    private func save(_ folders: [Status.Folder]) {
        guard let data = try? JSONEncoder().encode(folders), let json = String(data: data, encoding: .utf8) else { return }
        folderError = nil
        if let raw = json.withCString({ timeline_plugins_set_folders($0) }) {
            folderError = String(cString: raw)
            timeline_audio_free_string(raw)
        }
        refresh()
    }

    private func refresh() {
        guard let raw = timeline_plugins_status() else { return }
        defer { timeline_audio_free_string(raw) }
        let next = try? JSONDecoder().decode(Status.self, from: Data(bytes: raw, count: strlen(raw)))
        if status != next { status = next }
    }
}
#endif

struct HostedControls: View {
    let values: [String: EffectValue]
    let playback: SoundDeskPlayback
    let accent: Color
    let railColor: Color
    let knobSession: EffectKnobSession
    let background: Color
    let editable: Bool
    let editPending: Bool
    var modulation: (String) -> ModulationIndicator? = { _ in nil }

    @State private var error: String?
    @State private var inputs: SoundDeskPlayback.PluginInputs?
    @State private var search = ""
    @State private var liveReadings: LiveReadings?

    private struct LiveReadings: Equatable {
        let unit: UUID
        let values: [String: Double]
    }

    private struct Parameter: Identifiable {
        let id: UInt32
        let target: String?
        let name: String
        let value: Double
        let range: ClosedRange<Double>
        let step: Double?
        let readOnly: Bool
        let reset: Double
        let module: String

        init?(_ entry: EffectValue) {
            guard let fields = entry.object,
                  let definition = fields["definition"]?.object,
                  definition["hidden"]?.flag != true,
                  let number = definition["id"]?.number,
                  let id = UInt32(exactly: number),
                  let name = definition["name"]?.choice,
                  let domain = definition["domain"]?.object,
                  let value = fields["base_value"]?.number else { return nil }
            self.id = id
            target = fields["target"]?.choice?.lowercased()
            self.name = name
            self.value = value
            reset = definition["default_value"]?.number ?? value
            module = definition["module"]?.choice ?? ""
            readOnly = definition["read_only"]?.flag == true
            let lower = domain["minimum"]?.number ?? 0
            let upper = domain["maximum"]?.number ?? 1
            guard lower.isFinite, upper.isFinite, lower < upper, value.isFinite else { return nil }
            range = lower...upper
            if domain["stepped"]?.flag == true { step = 1 }
            else if let count = domain["step_count"]?.number, count > 0 { step = 1 / count }
            else { step = nil }
        }
    }

    var body: some View {
        let id = values["id"]?.choice.flatMap(UUID.init(uuidString:))
        let parameters = values["parameters"]?.array?.compactMap(Parameter.init) ?? []
        let telemetryUnit = values["enabled"]?.flag != false && parameters.contains(where: \.readOnly) ? id : nil
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 4) {
                Button("Open Editor", systemImage: "macwindow") {
                    guard !editPending, let id else { return }
                    perform { try playback.openPluginEditor(id) }
                }
                .disabled(!editable || id == nil || inputs?.editor == false)
                Button("Reload Plug-in", systemImage: "arrow.clockwise") {
                    if !editPending, let id, !playback.reloadPlugin(id) { error = "Could not reload the plug-in." }
                }
                .labelStyle(.iconOnly)
                .help("Reload last captured plug-in state")
                .disabled(!editable || id == nil || inputs?.error != nil)
            }
            if parameters.count > 4 { TextField("Search parameters", text: $search) }
            if !parameters.isEmpty || inputs?.ports.isEmpty == false {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 7) {
                        if let id, let inputs {
                            ForEach(inputs.ports) { port in
                                audioInput(port, unit: id, info: inputs)
                            }
                        }
                        let shown = parameters.filter {
                            search.isEmpty || $0.name.localizedCaseInsensitiveContains(search)
                                || $0.module.localizedCaseInsensitiveContains(search)
                        }
                        ForEach(shown) { parameter in
                            if let id { parameterControl(parameter, unit: id) }
                        }
                    }
                }
            }
            if let error = error ?? inputs?.error {
                Text(error).font(.caption).foregroundStyle(.secondary).lineLimit(3).help(error)
            }
            Spacer(minLength: 0)
            StripLabel(title: "Plug-in")
                .frame(maxWidth: .infinity)
        }
        .padding(8)
        .frame(width: 154)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(background, in: RoundedRectangle(cornerRadius: UnitStyle.stripCornerRadius))
        .controlSize(.small)
        .task(id: telemetryUnit) {
            liveReadings = nil
            guard let telemetryUnit else { return }
            while !Task.isCancelled {
                let readings = LiveReadings(unit: telemetryUnit, values: playback.pluginTelemetry(telemetryUnit))
                if readings != liveReadings { liveReadings = readings }
                try? await Task.sleep(for: .milliseconds(33))
            }
        }
        .task(id: [values["id"]?.choice ?? "",
                   String(describing: values["audio_inputs"]),
                   editable.description].joined()) {
            guard let id, editable else { return }
            for _ in 0..<3 {
                if let result = playback.pluginInputs(id) { inputs = result; return }
                try? await Task.sleep(for: .milliseconds(30))
                if Task.isCancelled { return }
            }
        }
    }

    private func audioInput(_ port: SoundDeskPlayback.PluginInputs.Port, unit: UUID,
                            info: SoundDeskPlayback.PluginInputs) -> some View {
        let route = info.routes[port.key] ?? .init()
        func update(_ change: (inout SoundDeskPlayback.PluginInputs.Route) -> Void) {
            guard editable, !editPending else { return }
            var next = route
            change(&next)
            if !playback.setPluginRoute(unit, key: port.key, route: next) {
                error = "Could not edit the plug-in audio input."
            }
        }
        return VStack(alignment: .leading, spacing: 3) {
            Text(port.name).font(.caption.weight(.semibold))
            Picker("Input", selection: Binding(get: { route.sourceTrack }, set: { source in
                update { $0.sourceTrack = source }
            })) {
                Text("None").tag(nil as UUID?)
                ForEach(info.tracks) { track in
                    Text(track.name).tag(Optional(track.id)).disabled(!track.available)
                }
            }
            if route.sourceTrack != nil {
                Picker("Tap", selection: Binding(get: { route.tap }, set: { tap in update { $0.tap = tap } })) {
                    Text("Pre-fader").tag("pre_fader")
                    Text("Post-fader").tag("post_fader")
                }
                Picker("Channels", selection: Binding(get: { route.channels }, set: { channels in update { $0.channels = channels } })) {
                    ForEach(["stereo", "left", "right", "mid", "side"], id: \.self) { channel in
                        Text(channel.capitalized).tag(channel)
                    }
                }
                Toggle("Enabled", isOn: Binding(get: { route.enabled }, set: { enabled in update { $0.enabled = enabled } }))
                EffectNumber(name: "Input Gain", value: route.gainDb, spec: .init(-120...24, step: 0.1),
                                     accent: accent, railColor: railColor, stripControl: true,
                                     liveEdit: .init(session: knobSession, pending: editPending, preview: { _ in },
                                                     commit: { gain in update { $0.gainDb = gain }; return true })) {
                    gain in update { $0.gainDb = gain }
                }
            }
            Divider()
        }
        .disabled(!editable)
        .allowsHitTesting(!editPending)
    }

    private func parameterControl(_ parameter: Parameter, unit: UUID) -> some View {
        func set(_ value: Double, mode: UInt8) -> Bool {
            // A cancelled preview still needs to restore the plugin parameter.
            guard mode == 2 || (editable && !editPending) else { return false }
            do {
                try playback.setPluginParameter(unit, parameter: parameter.id, value: value, mode: mode)
                error = nil
                return true
            } catch {
                self.error = error.localizedDescription
                return false
            }
        }
        let reading = parameter.readOnly && values["enabled"]?.flag != false && liveReadings?.unit == unit
            ? liveReadings?.values[String(parameter.id)] : nil
        return EffectNumber(name: parameter.name, value: reading ?? parameter.value,
                                    spec: .init(parameter.range, reset: parameter.reset, step: parameter.step),
                                    accent: accent, railColor: railColor, stripControl: true,
                                    modulation: { parameter.target.flatMap(modulation) },
                                    liveEdit: .init(session: knobSession, pending: editPending, preview: { value in
                                        _ = set(value ?? parameter.value, mode: value == nil ? 2 : 1)
                                    }, commit: { set($0, mode: 0) })) { _ = set($0, mode: 0) }
            .help(parameter.module.isEmpty ? parameter.name : parameter.module + " · " + parameter.name)
            .disabled(!editable || parameter.readOnly || inputs?.error != nil)
    }

    private func perform(_ action: () throws -> Void) {
        do { try action(); error = nil }
        catch { self.error = error.localizedDescription }
    }
}
