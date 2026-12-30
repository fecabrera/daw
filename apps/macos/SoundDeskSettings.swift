import SwiftUI

struct SoundDeskSettings: View {
    @Binding var appearance: SoundDeskAppearance
    @Binding var accent: SoundDeskAccent
    @Binding var theme: String
    let themes: SoundDeskThemeCatalog
    let themeFallback: String
    @Binding var quality: AudioPreferences.Quality
    @Binding var pageFrame: SoundDeskPageFrame.Settings
    @Binding var seekMode: TransportPreferences.Seek
    @Binding var seekCache: TransportPreferences.Cache
    @Binding var stretchEngine: TransportPreferences.Stretch
    @Binding var midiNoteSplit: MIDIPreferences.NoteSplit
    @Binding var countInBars: MIDIPreferences.CountIn
    @Binding var countInEnabled: Bool
    let devices: AudioPreferences
    let applyDevices: (AudioPreferences) async throws -> Void
    let midi: MIDIPreferences
    let midiStatus: MIDIPreferences.Status
    let midiAvailable: Bool
    let applyMIDI: (MIDIPreferences) async throws -> Void
    let refreshMIDI: () -> Bool
    let panicMIDI: () -> Void
    let recording: Bool
    let takeRetained: Bool
    let recoveries: [AudioRecording.Recovery]
    let retryTake: () -> Bool
    let showRecovery: () -> Void
#if os(iOS)
    @Binding var page: AppSettingsPage
#endif
#if os(macOS)
    let separationPreferences: SeparationPreferences
    let separating: Bool
    @Binding var autoUpdate: Bool
    let updates: SoundDeskUpdates
    let restartToUpdate: () -> Void
#endif

    @State private var catalog: AudioPreferences.Catalog?
    @State private var refreshing = false
    @State private var pendingDevices: AudioPreferences?
    @State private var error: String?
    @State private var draftQuality = AudioPreferences.Quality()
    @State private var pendingMIDI: MIDIPreferences?
    @State private var midiError: String?

    var body: some View {
        settingsTabs.task { draftQuality = quality }
    }

    private var settingsTabs: some View {
#if os(iOS)
        VStack(alignment: .leading, spacing: 0) {
            Text(page.title)
                .font(.title.bold())
                .accessibilityAddTraits(.isHeader)
                .padding(.horizontal, 20)
                .padding(.top, 16)
            TabView(selection: $page) {
                appearanceSettings
                    .tabItem { Label(AppSettingsPage.appearance.title, systemImage: "paintpalette") }
                    .tag(AppSettingsPage.appearance)
                audioSettings
                    .tabItem { Label(AppSettingsPage.audio.title, systemImage: "speaker.wave.2") }
                    .tag(AppSettingsPage.audio)
                midiSettings
                    .tabItem { Label(AppSettingsPage.midi.title, systemImage: "pianokeys") }
                    .tag(AppSettingsPage.midi)
                recordingSettings
                    .tabItem { Label(AppSettingsPage.recording.title, systemImage: "record.circle") }
                    .tag(AppSettingsPage.recording)
            }
        }
        .frame(idealWidth: 530, idealHeight: 520)
        .presentationSizing(.fitted)
        .presentationBackground { Color.soundDeskWindowBackground }
#else
        TabView {
            appearanceSettings
                .tabItem { Label("Appearance", systemImage: "paintpalette") }
            audioSettings
                .tabItem { Label("Audio", systemImage: "speaker.wave.2") }
            midiSettings
                .tabItem { Label("MIDI", systemImage: "pianokeys") }
            recordingSettings
                .tabItem { Label("Recording", systemImage: "record.circle") }
            PluginSettings()
                .tabItem { Label("Plug-ins", systemImage: "puzzlepiece.extension") }
            SeparationSettings(preferences: separationPreferences)
                .disabled(separating)
                .tabItem { Label("Stem Separation", systemImage: "waveform.path") }
            updateSettings
                .tabItem { Label("Updates", systemImage: "arrow.down.circle") }
        }
        .frame(width: 530, height: 520)
#endif
    }

#if os(macOS)
    private var updateSettings: some View {
        let status = updates.status
        return Form {
            Section {
                LabeledContent("Version", value: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")
                Toggle("Automatically update SoundDesk", isOn: $autoUpdate)
                    .help("Check for updates at launch and install verified updates when SoundDesk quits.")
            } header: {
                Text("Updates")
            } footer: {
                if status?.message.isEmpty != false {
                    checkForUpdates(status)
                }
            }
            if let status, !status.message.isEmpty {
                Section {
                    HStack {
                        Text(status.message).foregroundStyle(status.failed ? .red : .secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        if status.busy { ProgressView().controlSize(.small) }
                        if status.available {
                            Button("Download only") { updates.send(.downloadOnly) }
                                .buttonStyle(.bordered)
                                .tint(.primary)
                            Button("Download and install") { updates.send(.downloadAndInstall) }
                                .buttonStyle(.borderedProminent)
                        }
                        if status.ready {
                            if status.can_install {
                                Button("Install and restart", action: restartToUpdate)
                                    .buttonStyle(.borderedProminent)
                            } else {
                                Button("Open update package") { updates.send(.openPackage) }
                            }
                        }
                    }
                } footer: {
                    checkForUpdates(status)
                }
            }
        }
        .formStyle(.grouped)
    }

    private func checkForUpdates(_ status: SoundDeskUpdates.Status?) -> some View {
        Button("Check for updates") { updates.send(.check) }
            .buttonStyle(.bordered)
            .tint(.primary)
            .controlSize(.regular)
            .disabled(status?.busy == true || status?.ready == true)
            .padding(.top, 8)
    }
#endif

    private var midiSettings: some View {
        let selection = pendingMIDI ?? midi
        return Form {
            Section("MIDI Editing") {
                Picker("Split MIDI notes", selection: $midiNoteSplit) {
                    ForEach(MIDIPreferences.NoteSplit.allCases, id: \.self) { mode in
                        Text(mode.label).tag(mode)
                    }
                }
                .tint(.primary)
            }
            Section("MIDI Input") {
                Picker("MIDI input", selection: midiValue(\.device)) {
                    Text("Off").tag(nil as String?)
                    ForEach(midiStatus.devices) { device in
                        Text(device.name).tag(Optional(device.id))
                    }
                    if let id = selection.device, !midiStatus.devices.contains(where: { $0.id == id }) {
                        Text("Unavailable input").tag(Optional(id))
                    }
                }
                .disabled(recording || !midiAvailable || pendingMIDI != nil)
                Picker("MIDI channel", selection: midiValue(\.channel)) {
                    Text("All channels").tag(nil as Int?)
                    ForEach(0..<16, id: \.self) { channel in
                        Text("Channel \(channel + 1)").tag(Optional(channel))
                    }
                }
                .disabled(recording || !midiAvailable || pendingMIDI != nil)
                LabeledContent("Status", value: midiStatus.connected ? "Connected" : selection.device == nil ? "Off" : "Disconnected")
                Button("Refresh Devices") { requestMIDIRefresh() }
                    .disabled(!midiAvailable)
                if let message = midiError ?? midiStatus.error {
                    Text(message).foregroundStyle(.red)
                }
            }
            .tint(.primary)
        }
        .formStyle(.grouped)
        .task(id: midiAvailable) {
            if midiAvailable { requestMIDIRefresh() }
        }
    }

    private var recordingSettings: some View {
        Form {
            Section("Count-in") {
                Toggle("Count-in enabled", isOn: $countInEnabled)
                    .toggleStyle(.switch)
                Picker("Count-in length", selection: $countInBars) {
                    ForEach(MIDIPreferences.CountIn.allCases, id: \.self) { option in
                        Text(option.label).tag(option)
                    }
                }
                .tint(.primary)
            }
            Section("MIDI Recording") {
                LabeledContent("Recording offset") {
                    HStack(spacing: 5) {
                        TextField("Recording offset", value: midiValue(\.recordingOffsetMs), format: .number)
                            .labelsHidden()
                            .multilineTextAlignment(.trailing)
                            .monospacedDigit()
                            .frame(width: 60)
                        Text("ms").foregroundStyle(.secondary)
                        Stepper("Recording offset", value: midiValue(\.recordingOffsetMs), in: -200...200)
                            .labelsHidden()
                    }
                    .disabled(recording || !midiAvailable || pendingMIDI != nil)
                }
                .help("Shift captured MIDI notes. Positive values place notes later.")
                Button("Panic", action: panicMIDI)
                    .tint(.primary)
                    .disabled(!midiAvailable)
                    .help("Release live MIDI notes and finish an active take.")
                if let midiError {
                    Text(midiError).foregroundStyle(.red)
                }
            }
            if takeRetained || !recoveries.isEmpty {
                Section("Take Recovery") {
                    if takeRetained {
                        Button("Retry take publication") {
                            if !retryTake() { midiError = "The recovery worker is busy." }
                        }
                        .tint(.primary)
                        .disabled(recording)
                    }
                    if !recoveries.isEmpty {
                        Button("Project Recovery…", action: showRecovery)
                            .tint(.primary)
                            .disabled(recording || takeRetained)
                    }
                }
            }
        }
        .formStyle(.grouped)
    }

    private func midiValue<Value>(_ key: WritableKeyPath<MIDIPreferences, Value>) -> Binding<Value> {
        Binding(get: { (pendingMIDI ?? midi)[keyPath: key] }, set: { value in
            var next = midi
            next[keyPath: key] = value
            next.recordingOffsetMs = min(200, max(-200, next.recordingOffsetMs))
            guard next != midi, pendingMIDI == nil else { return }
            pendingMIDI = next
            Task {
                defer { pendingMIDI = nil }
                do {
                    try await applyMIDI(next)
                    midiError = nil
                } catch {
                    midiError = error.localizedDescription
                }
            }
        })
    }

    private func requestMIDIRefresh() {
        midiError = refreshMIDI() ? nil : "The MIDI input worker is busy. Try again."
    }

    private var appearanceSettings: some View {
        let themeSettings = ThemeSettings(selection: $theme, catalog: themes, fallback: themeFallback)
        return Form {
            Section {
                Picker("Mode", selection: $appearance) {
                    ForEach(SoundDeskAppearance.allCases, id: \.self) { mode in
                        Text(mode.label).tag(mode)
                    }
                }
                .pickerStyle(.segmented)
                LabeledContent("Accent color") {
                    HStack(spacing: 6) {
                        ForEach(SoundDeskAccent.allCases, id: \.self) { choice in
                            accentSwatch(choice)
                        }
                    }
                }
            } header: {
#if os(macOS)
                Text("Appearance")
#endif
            }
            themeSettings
            Self.pageFrameSection($pageFrame)
        }
        .formStyle(.grouped)
    }

    static func pageFrameSection(_ pageFrame: Binding<SoundDeskPageFrame.Settings>) -> some View {
        Section {
            Toggle("Frame around the page", isOn: pageFrame.enabled)
                .toggleStyle(.switch)
            Toggle("Tint frame with accent color", isOn: pageFrame.tinted)
                .toggleStyle(.switch)
            frameSlider("Tint strength", value: pageFrame.tintStrength, range: 0...100, unit: .percent)
                .disabled(!pageFrame.wrappedValue.tinted)
            frameSlider("Frame width", value: pageFrame.width, range: SoundDeskDefaults.shared.pageFrameWidthRange, unit: .points)
                .disabled(!pageFrame.wrappedValue.enabled)
            frameSlider("Page corners", value: pageFrame.corners, range: SoundDeskDefaults.shared.pageFrameCornerRange, unit: .points)
                .disabled(!pageFrame.wrappedValue.enabled)
            Picker("In full screen", selection: pageFrame.fullScreen) {
                ForEach(SoundDeskPageFrame.FullScreen.allCases, id: \.self) { option in
                    Text(option.label).tag(option)
                }
            }
            .tint(.primary)
        } header: {
            Text("Page Frame")
        } footer: {
            Text("Press ⌥⌘F to turn the frame on or off.")
        }
    }

    private var audioSettings: some View {
        Form {
            Section {
                devicePicker("Output device", key: \.outputDevice, choices: catalog?.outputs ?? [])
                devicePicker("Input device", key: \.inputDevice, choices: catalog?.inputs ?? [])
                HStack {
                    Button("Refresh Devices") { Task { await refreshDevices() } }
                        .tint(.primary)
                        .disabled(recording || refreshing || pendingDevices != nil)
                    if refreshing {
                        ProgressView().controlSize(.small)
                            .accessibilityLabel("Checking audio devices")
                    }
                }
                Text("Changing output stops playback. Audio tracks record from the selected input.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if let error {
                    Text(error).foregroundStyle(.red)
                }
            } header: {
#if os(macOS)
                Text("Audio")
#endif
            }
            Section("Playback") {
                Picker("Seek mode", selection: $seekMode) {
                    ForEach(TransportPreferences.Seek.allCases, id: \.self) { mode in
                        Text(mode.rawValue.capitalized).tag(mode).help(mode.help)
                    }
                }
                .help(seekMode.help)
                Picker("Seek cache", selection: $seekCache) {
                    ForEach(TransportPreferences.Cache.allCases, id: \.self) { profile in
                        Text(profile.rawValue.capitalized).tag(profile)
                    }
                }
            }
            .tint(.primary)
            Section("Time Stretch") {
                Picker("Default engine", selection: $stretchEngine) {
                    ForEach(TransportPreferences.Stretch.allCases, id: \.self) { engine in
                        Text(engine.label).tag(engine)
                    }
                }
                Text("New projects use this engine. Change an open project in Project Settings.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .tint(.primary)
            Section("Audio Quality Defaults") {
                Picker("Sample rate", selection: $draftQuality.sampleRateHz) {
                    ForEach(catalog?.sampleRates ?? [draftQuality.sampleRateHz], id: \.self) { rate in
                        Text(verbatim: "\(rate) Hz").tag(rate)
                    }
                }
                .tint(.primary)
                Picker("Buffer size", selection: $draftQuality.bufferSizeFrames) {
                    ForEach(catalog?.bufferSizes ?? [draftQuality.bufferSizeFrames], id: \.self) { frames in
                        Text(verbatim: "\(frames) samples").tag(frames)
                    }
                }
                .tint(.primary)
                Text("These defaults apply to new projects. Opened projects use their saved audio quality.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                HStack {
                    Spacer()
                    Button("Cancel") { draftQuality = quality }
                        .tint(.primary)
                    Button("Apply") { quality = draftQuality }
                        .buttonStyle(.borderedProminent)
                }
                .disabled(draftQuality == quality)
            }
        }
        .formStyle(.grouped)
        .task {
            if catalog == nil { await refreshDevices() }
        }
    }

    private enum FrameSliderUnit {
        case points, percent

        func label(for value: Double) -> String {
            switch self {
            case .points: value.formatted(.number.precision(.fractionLength(0))) + " pt"
            case .percent: (value / 100).formatted(.percent.precision(.fractionLength(0)))
            }
        }
    }

    private static func frameSlider(_ title: String, value: Binding<Double>, range: ClosedRange<Double>,
                             unit: FrameSliderUnit) -> some View {
        let label = unit.label(for: value.wrappedValue)
        let sliderValue = Binding(get: { value.wrappedValue }, set: { next in
            if unit == .points, next != value.wrappedValue { TimelineSnapFeedback<Double>.pulse() }
            value.wrappedValue = next
        })
        return LabeledContent(title) {
            HStack(spacing: 12) {
                Slider(value: sliderValue, in: range, step: 1) { Text(title) }
                    .labelsHidden()
                    .frame(width: 155)
                    .accessibilityValue(label)
                Text(label)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .frame(width: 42, alignment: .trailing)
                    .accessibilityHidden(true)
            }
        }
    }

    private func accentSwatch(_ choice: SoundDeskAccent) -> some View {
        Button {
            accent = choice
        } label: {
            Circle()
                .strokeBorder(.primary.opacity(accent == choice ? 0.75 : 0), lineWidth: 1)
                .overlay { Circle().fill(choice.color).padding(3) }
                .frame(width: 22, height: 22)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(choice.label)
        .accessibilityLabel(choice.label)
        .accessibilityAddTraits(accent == choice ? .isSelected : [])
    }

    private func devicePicker(_ title: String, key: WritableKeyPath<AudioPreferences, AudioPreferences.Device?>,
                              choices: [AudioPreferences.Device]) -> some View {
        let selected = (pendingDevices ?? devices)[keyPath: key]
        return Picker(title, selection: Binding(get: { selected }, set: { choice in
            var next = devices
            next[keyPath: key] = choice
            guard next != devices else { return }
            pendingDevices = next
            Task {
                defer { pendingDevices = nil }
                do {
                    try await applyDevices(next)
                    error = nil
                } catch {
                    self.error = error.localizedDescription
                }
            }
        })) {
            Text("System default").tag(nil as AudioPreferences.Device?)
            ForEach(choices, id: \.self) { device in
                Text(device.label).tag(Optional(device))
            }
            if let selected, !choices.contains(selected) {
                Text("\(selected.label) (unavailable)").tag(Optional(selected))
            }
        }
        .tint(.primary)
        .disabled(recording || refreshing || pendingDevices != nil)
    }

    private func refreshDevices() async {
        refreshing = true
        defer { refreshing = false }
        do {
            catalog = try await AudioPreferences.Catalog.load()
            error = catalog?.error
        } catch {
            self.error = error.localizedDescription
        }
    }
}
