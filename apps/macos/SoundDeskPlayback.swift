import Foundation

@MainActor
final class SoundDeskPlayback {
    struct Levels: Equatable {
        var left: Float = 0
        var right: Float = 0
        var heldLeft: Float = 0
        var heldRight: Float = 0
        var clipped = false
    }

    enum TimingChange: Equatable {
        case tempo(UInt64, Double)
        case signature(UInt64, SoundDeskProject.Signature)
        case arrangement(TimelineArrangementEdit)
        case catalogUnits(CatalogUnitEdit)
    }

    struct TimingReply: Decodable, Sendable {
        let project: SoundDeskProject?
        let error: String?
        var processingChanged: Bool? = nil
    }

    struct TempoPreview: Decodable {
        let bpm: Double
        let events: [SoundDeskProject.Timing.Tempo]
    }

    struct TrackMoveReply: Decodable {
        let error: String?
        let tracks: [SoundDeskProject.Track]?
        let selection: [SoundDeskProject.Row.ID]?
    }

    // The main actor makes all calls. The immutable owner also permits closing
    // the Rust worker from deinit without tying teardown to the main actor.
    private final class Handle: @unchecked Sendable {
        let pointer: OpaquePointer
        let accessURL: URL?
        var importedURLs: [URL] = []

        init(_ pointer: OpaquePointer, accessURL: URL?) {
            self.pointer = pointer
            self.accessURL = accessURL
        }

        deinit {
            timeline_audio_close(pointer)
            accessURL?.stopAccessingSecurityScopedResource()
            for url in importedURLs { url.stopAccessingSecurityScopedResource() }
        }
    }

    private let handle: Handle
    private var documentPending = false
    private var pendingFileProbe: FileProbe?
    private(set) var pluginCatalogRevision: UInt64 = 0

    struct PluginInputs: Decodable {
        struct Port: Decodable, Identifiable {
            let key: String
            let name: String
            var id: String { key }
        }

        struct Track: Decodable, Identifiable {
            let id: UUID
            let name: String
            let available: Bool
        }

        struct Route: Codable {
            var sourceTrack: UUID?
            var tap = "pre_fader"
            var channels = "stereo"
            var gainDb: Double = 0
            var enabled = true
        }

        let ports: [Port]
        let tracks: [Track]
        let routes: [String: Route]
        let editor: Bool
        let error: String?
    }

    func pluginInputs(_ unit: UUID) -> PluginInputs? {
        guard let raw = unit.uuidString.withCString({ timeline_plugins_inputs(pointer, $0) }) else { return nil }
        defer { timeline_audio_free_string(raw) }
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(PluginInputs.self, from: Data(bytes: raw, count: strlen(raw)))
    }

    func setPluginRoute(_ unit: UUID, key: String, route: PluginInputs.Route) -> Bool {
        struct Request: Encodable {
            let unit: UUID
            let key: String
            let sourceTrack: UUID?
            let tap: String
            let channels: String
            let gainDb: Double
            let enabled: Bool
        }
        let request = Request(unit: unit, key: key, sourceTrack: route.sourceTrack, tap: route.tap,
                              channels: route.channels, gainDb: route.gainDb, enabled: route.enabled)
        guard let json = try? Self.encoded(request) else { return false }
        return json.withCString { timeline_plugins_route(pointer, $0) }
    }

    func pumpPlugins() { pluginCatalogRevision = timeline_plugins_pump(pointer) }
    func takePluginEdit() -> Bool { timeline_plugins_take_edit(pointer) }

    func pluginTelemetry(_ unit: UUID) -> [String: Double] {
        guard let raw = unit.uuidString.withCString({ timeline_plugins_telemetry(pointer, $0) }) else { return [:] }
        defer { timeline_audio_free_string(raw) }
        return (try? JSONDecoder().decode([String: Double].self, from: Data(bytes: raw, count: strlen(raw)))) ?? [:]
    }

    func openPluginEditor(_ id: UUID) throws {
        try readPluginError(id.uuidString.withCString { timeline_plugins_editor(pointer, $0) })
    }

    func setPluginParameter(_ id: UUID, parameter: UInt32, value: Double, mode: UInt8 = 0) throws {
        try readPluginError(id.uuidString.withCString { timeline_plugins_parameter(pointer, $0, parameter, value, mode) })
    }

    func reloadPlugin(_ id: UUID) -> Bool {
        id.uuidString.withCString { timeline_plugins_reload(pointer, $0) }
    }

    private func readPluginError(_ raw: UnsafeMutablePointer<CChar>?) throws {
        guard let raw else { return }
        defer { timeline_audio_free_string(raw) }
        throw AudioPreferences.Error(message: String(cString: raw))
    }
    private var effectPlotRevision: UInt64 = 0
    private var effectPlotRequestInFlight = false
    private var effectPlotWaiters: [CheckedContinuation<Void, Never>] = []
    private var audioAnalysisInFlight = false
    private var audioAnalysisWaiters: [CheckedContinuation<Void, Never>] = []
    private var pointer: OpaquePointer { handle.pointer }

    init(manifest: URL?, accessURL: URL?, devices: AudioPreferences = .init(),
         demoQuality: AudioPreferences.Quality? = nil, midi: MIDIPreferences = .init(),
         recoveryRoot: URL? = nil, transport: TransportPreferences = .init()) throws {
        struct Options: Encodable {
            let devices: AudioPreferences
            let quality: AudioPreferences.Quality?
            let midi: MIDIPreferences
            let recoveryRoot: String?
            let playback: TransportPreferences
        }
        let options = try Self.encoded(Options(devices: devices, quality: demoQuality, midi: midi,
                                               recoveryRoot: recoveryRoot?.path, playback: transport))
        let scoped = accessURL?.startAccessingSecurityScopedResource() == true
        let audio = options.withCString { options in
            if let manifest { return manifest.path.withCString { timeline_audio_open($0, options) } }
            return timeline_audio_open(nil, options)
        }
        guard let audio else {
            if scoped { accessURL?.stopAccessingSecurityScopedResource() }
            throw CocoaError(.featureUnsupported)
        }
        handle = Handle(audio, accessURL: scoped ? accessURL : nil)
    }

    func configureTransport(_ settings: TransportPreferences) -> Bool {
        guard let json = try? Self.encoded(settings) else { return false }
        return json.withCString { timeline_audio_set_playback(pointer, $0) }
    }

    func setCacheInteraction(_ active: Bool) {
        timeline_audio_cache_interaction(pointer, active)
    }

    struct MemoryDetails: Decodable {
        struct Performance: Decodable {
            let outputBytes: UInt64
            let activationMs: Double
            let modelBytes: UInt64
            let scheduleBytes: UInt64
            let dspBytes: UInt64
            let checkpointBytes: UInt64
            let warmCursorBytes: UInt64
            let checkpoints: UInt64
            let parallelBytes: UInt64
        }

        let profile: String
        let checkpointLimit: UInt64
        let modelBytes: UInt64
        let audioBytes: UInt64
        let audioLimit: UInt64
        let historyModelBytes: UInt64
        let retainedModelBytes: UInt64
        let retainedAudioBytes: UInt64
        let performance: Performance?
    }

    func memoryDetails() async -> MemoryDetails? {
        guard timeline_audio_request_memory_details(pointer) else { return nil }
        let deadline = ContinuousClock.now + .seconds(5)
        while !Task.isCancelled, ContinuousClock.now < deadline {
            if let details: MemoryDetails = decode(timeline_audio_take_memory_details(pointer)) { return details }
            try? await Task.sleep(for: .milliseconds(35))
        }
        return nil
    }

    func loadDocument() async throws -> SoundDeskProject {
        while !status.ready {
            if let error = takeError() { throw AudioPreferences.Error(message: error) }
            try await Task.sleep(for: .milliseconds(30))
        }
        guard let encoded = timeline_audio_document_snapshot(pointer) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        let data = Data(bytes: encoded, count: strlen(encoded))
        timeline_audio_free_string(encoded)
        return try await Task.detached(priority: .userInitiated) {
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            return try decoder.decode(SoundDeskProject.self, from: data).prepared()
        }.value
    }

    func document(_ request: SoundDeskDocumentRequest,
                  sourceProgress: ((SourceProgress) -> Void)? = nil) async throws -> SoundDeskDocumentReply {
        let json = try Self.encoded(request)
        guard !documentPending, status.ready, json.withCString({ timeline_audio_document(pointer, $0) }) else {
            throw AudioPreferences.Error(message: "The project worker could not accept the request.")
        }
        documentPending = true
        defer { documentPending = false }
        while true {
            if let encoded = timeline_audio_take_document_reply(pointer) {
                let data = Data(bytes: encoded, count: strlen(encoded))
                timeline_audio_free_string(encoded)
                let reply = try await Task.detached(priority: .userInitiated) {
                    let decoder = JSONDecoder()
                    decoder.keyDecodingStrategy = .convertFromSnakeCase
                    var reply = try decoder.decode(SoundDeskDocumentReply.self, from: data)
                    reply.project = try reply.project?.prepared()
                    return reply
                }.value
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                return reply
            }
            if let sourceProgress, let progress: SourceProgress = decode(timeline_audio_source_progress(pointer)) {
                sourceProgress(progress)
            }
            try await Task.sleep(for: .milliseconds(30))
        }
    }

    var separationProgress: Double { timeline_audio_separation_progress(pointer) }
    var exportProgress: Double { timeline_audio_export_progress(pointer) }

    func cancelSeparation() { timeline_audio_cancel_separation(pointer) }
    func cancelSourceOperation() -> Bool { timeline_audio_cancel_source_operation(pointer) }

    func saveAs(parent: URL, name: String, display: SoundDeskProject.Display? = nil) async throws -> SoundDeskDocumentReply {
        let scoped = parent.startAccessingSecurityScopedResource()
        do {
            let reply = try await document(.init(operation: .saveAs, name: name, parent: parent.path, display: display))
            if scoped { handle.importedURLs.append(parent) }
            return reply
        } catch {
            if scoped { parent.stopAccessingSecurityScopedResource() }
            throw error
        }
    }

    nonisolated static func demoManifest(_ manifest: URL, quality: AudioPreferences.Quality) async throws -> Data {
        try await Task.detached(priority: .userInitiated) {
            guard let value = manifest.path.withCString({
                timeline_audio_demo_manifest($0, quality.sampleRateHz, quality.bufferSizeFrames)
            }) else {
                throw CocoaError(.fileReadCorruptFile)
            }
            defer { timeline_audio_free_string(value) }
            return Data(bytes: value, count: strlen(value))
        }.value
    }

    func setDevices(_ devices: AudioPreferences) async throws {
        struct Reply: Decodable {
            let error: String?
        }
        guard status.ready else {
            throw AudioPreferences.Error(message: "Wait for project audio to finish preparing.")
        }
        let json = try Self.encoded(devices)
        guard json.withCString({ timeline_audio_set_devices(pointer, $0) }) else {
            throw AudioPreferences.Error(message: "The audio engine could not accept the device change.")
        }
        while true {
            if let reply: Reply = decode(timeline_audio_take_device_reply(pointer)) {
                if let message = reply.error { throw AudioPreferences.Error(message: message) }
                return
            }
            try await Task.sleep(for: .milliseconds(30))
        }
    }

    var status: TimelineAudioStatus { timeline_audio_status(pointer) }
    var midiStatus: MIDIPreferences.Status? { decode(timeline_midi_status(pointer)) }

    func refreshMIDIDevices() -> Bool { timeline_midi_refresh(pointer) }

    func setMIDI(_ preferences: MIDIPreferences) async throws -> MIDIPreferences.Reply {
        let change = MIDIPreferences.Change(id: UUID(), preferences: preferences)
        let json = try Self.encoded(change)
        guard json.withCString({ timeline_midi_configure(pointer, $0) }) else {
            throw AudioPreferences.Error(message: "The MIDI input worker is busy. Try again.")
        }
        let clock = ContinuousClock()
        let deadline = clock.now + .seconds(10)
        while clock.now < deadline {
            if let reply: MIDIPreferences.Reply = decode(timeline_midi_take_reply(pointer)),
               reply.id == change.id { return reply }
            try await Task.sleep(for: .milliseconds(30))
        }
        throw AudioPreferences.Error(message: "The MIDI input did not respond.")
    }

    func setMIDITargets(_ tracks: [UUID]) {
        guard let json = try? Self.encoded(tracks) else { return }
        json.withCString { timeline_midi_targets(pointer, $0) }
    }

    func setInputMonitoring(_ routes: [AudioRecording.Route]) {
        guard let json = try? Self.encoded(routes) else { return }
        json.withCString { timeline_audio_monitor(pointer, $0) }
    }

    func record(_ request: AudioRecording.Request) -> Bool {
        guard let json = try? Self.encoded(request) else { return false }
        return json.withCString { timeline_audio_record(pointer, $0) }
    }

    func releaseMIDIOnFocusLoss() { timeline_audio_midi_focus_lost(pointer) }
    func retryTake() -> Bool { timeline_audio_retry_take(pointer) }

    func resolveRecovery(_ id: UUID, action: AudioRecording.RecoveryAction) -> Bool {
        struct Request: Encodable {
            let id: UUID
            let action: AudioRecording.RecoveryAction
        }
        guard let json = try? Self.encoded(Request(id: id, action: action)) else { return false }
        return json.withCString { timeline_audio_resolve_recovery(pointer, $0) }
    }

    func takeRecoveryReply() -> AudioRecording.RecoveryReply? {
        decode(timeline_audio_take_recovery_reply(pointer))
    }

    func closeRecoveryStorage() async {
        while !timeline_audio_stop_recovery_storage(pointer) {
            try? await Task.sleep(for: .milliseconds(25))
        }
        while !timeline_audio_recovery_storage_stopped(pointer) {
            try? await Task.sleep(for: .milliseconds(25))
        }
    }

    func recordingPeak(_ id: UUID) -> Float {
        id.uuidString.withCString { timeline_audio_recording_peak(pointer, $0) }
    }

    func recordingRecoveries() -> [AudioRecording.Recovery] {
        decode(timeline_audio_recording_recoveries(pointer)) ?? []
    }

    func takeRecordingPreview() -> AudioRecording.Preview? {
        decode(timeline_audio_take_recording_preview(pointer))
    }

    func takeRecordingReply() async -> AudioRecording.Reply? {
        guard var reply: AudioRecording.Reply = decode(timeline_audio_take_recording_reply(pointer)) else { return nil }
        let unprepared = reply.project
        guard let project = try? await Task.detached(priority: .userInitiated, operation: {
            try unprepared.prepared()
        }).value else { return nil }
        reply.project = project
        return reply
    }

    func panicMIDI() { timeline_midi_panic(pointer) }
    func toggle() -> Bool { timeline_audio_toggle(pointer) }
    func pause() -> Bool { timeline_audio_pause(pointer) }
    func stop() -> Bool { timeline_audio_stop(pointer) }
    func seek(_ frame: UInt64) -> Bool { timeline_audio_seek(pointer, frame) }

    func changeTiming(_ change: TimingChange) -> Bool {
        switch change {
        case .tempo(let frame, let bpm):
            return timeline_audio_set_tempo(pointer, frame, Float(bpm))
        case .signature(let frame, let signature):
            return timeline_audio_set_signature(pointer, frame, signature.numerator, signature.denominator)
        case .arrangement(let request):
            guard let json = try? Self.encoded(request) else { return false }
            return json.withCString { timeline_audio_edit_arrangement(pointer, $0) }
        case .catalogUnits(let request):
            guard let json = try? Self.encoded(request) else { return false }
            return json.withCString { timeline_audio_add_catalog_units(pointer, $0) }
        }
    }

    func takeTimingEdit() async -> TimingReply? {
        await projectReply(timeline_audio_take_timing_edit(pointer))
    }

    func previewTempo(_ change: TimingChange) -> TempoPreview? {
        switch change {
        case .tempo(let frame, let bpm):
            return decode(timeline_audio_preview_tempo(pointer, frame, Float(bpm), nil))
        case .arrangement(let request) where request.affectsTempo:
            guard let json = try? Self.encoded(request) else { return nil }
            return json.withCString { decode(timeline_audio_preview_tempo(pointer, 0, 0, $0)) }
        default:
            return nil
        }
    }

    func canTransferEffect(_ request: CatalogUnitEdit) -> Bool {
        guard let json = try? Self.encoded(request) else { return false }
        return json.withCString { timeline_audio_can_transfer_effect(pointer, $0) }
    }

    func previewEffect(_ request: CatalogUnitEdit?) {
        if let request {
            guard let json = try? Self.encoded(request) else { return }
            _ = json.withCString { timeline_audio_preview_effect(pointer, $0) }
        } else {
            _ = timeline_audio_preview_effect(pointer, nil)
        }
    }

    func previewNotePitch(_ request: MIDIPitchPreview?) {
        if let request {
            guard let json = try? Self.encoded(request) else { return }
            _ = json.withCString { timeline_audio_preview_note_pitch(pointer, $0) }
        } else {
            _ = timeline_audio_preview_note_pitch(pointer, nil)
        }
    }

    static func dynamicsCurve(_ settings: [String: EffectValue], expanding: Bool) -> EffectResponse {
        guard let threshold = settings["threshold_db"]?.number,
              let ratio = settings["ratio"]?.number,
              let knee = settings["knee_db"]?.number,
              let raw = timeline_audio_dynamics_curve(
                  Float(threshold), Float(ratio), Float(knee), Float(settings["curve"]?.number ?? 0), expanding
              ) else { return .init() }
        defer { timeline_audio_free_string(raw) }
        return (try? JSONDecoder().decode(EffectResponse.self,
                                         from: Data(bytes: raw, count: strlen(raw)))) ?? .init()
    }

    static func multibandEQResponse(_ settings: [String: EffectValue],
                                    sampleRate: UInt32) -> EffectResponse {
        guard let json = try? encoded(settings),
              let raw = json.withCString({ timeline_audio_multiband_eq_response($0, sampleRate) }) else {
            return .init()
        }
        defer { timeline_audio_free_string(raw) }
        return (try? JSONDecoder().decode(EffectResponse.self,
                                         from: Data(bytes: raw, count: strlen(raw)))) ?? .init()
    }

    func effectResponse(_ id: UUID, band: UUID? = nil, preview: EffectEdit? = nil) async -> EffectResponse {
        let json = preview.flatMap { try? Self.encoded($0) }
        return await Task.detached(priority: .userInitiated) { [handle] in
            let result = id.uuidString.withCString { effect in
                func response(_ draft: UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>? {
                    if let band {
                        return band.uuidString.withCString { timeline_audio_effect_response(handle.pointer, effect, $0, draft) }
                    }
                    return timeline_audio_effect_response(handle.pointer, effect, nil, draft)
                }
                if let json { return json.withCString(response) }
                return response(nil)
            }
            guard let raw = result else { return EffectResponse() }
            defer { timeline_audio_free_string(raw) }
            return (try? JSONDecoder().decode(EffectResponse.self, from: Data(bytes: raw, count: strlen(raw)))) ?? .init()
        }.value
    }

    func effectPlots(_ ids: [UUID], includeBody: Bool = true) async -> [String: EffectTelemetry]? {
        await effectPlots(ids.map { .init(id: $0, includeBody: includeBody) })
    }

    func effectPlots(_ requests: [EffectTelemetry.Request]) async -> [String: EffectTelemetry]? {
        guard let data = await takeEffectPlotData(requests), !Task.isCancelled else { return nil }
        let reading = await Task.detached(priority: .userInitiated) {
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            return try? decoder.decode([String: EffectTelemetry].self, from: data)
        }.value
        return Task.isCancelled ? nil : reading
    }

    private func takeEffectPlotData(_ requests: [EffectTelemetry.Request]) async -> Data? {
        // The bridge has one reply slot. Each lane must collect its reply before the next request.
        if effectPlotRequestInFlight {
            await withCheckedContinuation { effectPlotWaiters.append($0) }
        } else {
            effectPlotRequestInFlight = true
        }
        defer {
            if effectPlotWaiters.isEmpty {
                effectPlotRequestInFlight = false
            } else {
                effectPlotWaiters.removeFirst().resume()
            }
        }

        guard !Task.isCancelled, let json = try? Self.encoded(requests) else { return nil }
        effectPlotRevision &+= 1
        let revision = effectPlotRevision
        guard json.withCString({ timeline_audio_request_effect_plots(pointer, revision, $0) }) else { return nil }
        for _ in 0..<12 {
            guard !Task.isCancelled else { return nil }
            if let raw = timeline_audio_take_effect_plots(pointer, revision) {
                defer { timeline_audio_free_string(raw) }
                return Data(bytes: raw, count: strlen(raw))
            }
            try? await Task.sleep(for: .milliseconds(16))
        }
        return nil
    }

    func loudnessAction(_ id: UUID, reset: Bool) {
        _ = id.uuidString.withCString { timeline_audio_loudness_action(pointer, $0, reset) }
    }

    func toggleEffectBandSolo(_ effect: UUID, band: UUID) {
        _ = effect.uuidString.withCString { effect in
            band.uuidString.withCString { timeline_audio_toggle_effect_band_solo(pointer, effect, $0) }
        }
    }

    func resetEffectOutput(_ effect: UUID) {
        _ = effect.uuidString.withCString { timeline_audio_reset_effect_output(pointer, $0) }
    }

    func effectModulation(_ id: UUID, on track: UUID?) async -> ParameterModulation? {
        await Task.detached { [handle] in
            let raw = id.uuidString.withCString { effect in
                if let track {
                    return track.uuidString.withCString { timeline_audio_effect_modulation(handle.pointer, $0, effect) }
                }
                return timeline_audio_effect_modulation(handle.pointer, nil, effect)
            }
            guard let raw else { return nil }
            defer { timeline_audio_free_string(raw) }
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            return try? decoder.decode(ParameterModulation.self, from: Data(bytes: raw, count: strlen(raw)))
        }.value
    }

    enum InstrumentPlotKind: UInt8 {
        case envelope, amplitudeEnvelope, sample
    }

    struct InstrumentPlotPosition: Equatable {
        let position: Double
        let level: Double
    }

    func instrumentDisplay(_ track: UUID) -> InstrumentDisplay {
        guard let raw = track.uuidString.withCString({ timeline_audio_instrument_display(pointer, $0) }) else {
            return .init()
        }
        defer { timeline_audio_free_string(raw) }
        return (try? JSONDecoder().decode(InstrumentDisplay.self,
                                         from: Data(bytes: raw, count: strlen(raw)))) ?? .init()
    }

    func instrumentPlot(_ id: UUID, track: UUID, kind: InstrumentPlotKind) -> InstrumentPlotPosition? {
        let reading = track.uuidString.withCString { track in
            id.uuidString.withCString { timeline_audio_instrument_plot_position(pointer, track, $0, kind.rawValue) }
        }
        return reading.active ? .init(position: Double(reading.position), level: Double(reading.level)) : nil
    }

    struct SidechainReading: Equatable {
        let input: Double
        let value: Double
        let peakInput: Double
        let peakValue: Double
    }

    func monitorSidechain(_ route: UUID, source: UUID, enabled: Bool) {
        route.uuidString.withCString { route in
            source.uuidString.withCString { timeline_audio_monitor_sidechain(pointer, route, $0, enabled) }
        }
    }

    func sidechainReading(_ route: UUID, source: UUID) -> SidechainReading? {
        let reading = route.uuidString.withCString { route in
            source.uuidString.withCString { timeline_audio_sidechain_reading(pointer, route, $0) }
        }
        return reading.active ? .init(input: Double(reading.input), value: Double(reading.value),
                                      peakInput: Double(reading.peak_input), peakValue: Double(reading.peak_value)) : nil
    }

    static func sidechainCurve(lower: Double, upper: Double, amplitude: Bool, invert: Bool) -> [Double] {
        var samples = Array(repeating: Float.zero, count: 161)
        let valid = samples.withUnsafeMutableBufferPointer {
            timeline_audio_sidechain_curve(Float(lower), Float(upper), amplitude, invert, $0.baseAddress, $0.count)
        }
        return valid ? samples.map(Double.init) : []
    }

    func instrumentModulation(_ component: InstrumentEdit.Component, owner: UUID,
                              track: UUID) async -> ParameterModulation? {
        guard let json = try? Self.encoded(component) else { return nil }
        return await Task.detached { [handle] in
            let raw = track.uuidString.withCString { track in
                owner.uuidString.withCString { owner in
                    json.withCString { timeline_audio_instrument_modulation(handle.pointer, track, owner, $0) }
                }
            }
            guard let raw else { return nil }
            defer { timeline_audio_free_string(raw) }
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            return try? decoder.decode(ParameterModulation.self, from: Data(bytes: raw, count: strlen(raw)))
        }.value
    }

    func canTransferComponents(_ drop: InstrumentEdit.ComponentDrop, track: UUID) -> Bool {
        guard let json = try? Self.encoded(drop) else { return false }
        return track.uuidString.withCString { track in
            json.withCString { timeline_audio_can_transfer_components(pointer, track, $0) }
        }
    }

    func canDropComponents(_ request: CatalogUnitEdit) -> Bool {
        guard let json = try? Self.encoded(request) else { return false }
        return json.withCString { timeline_audio_can_drop_components(pointer, $0) }
    }

    static func catalogs() -> CatalogLibrary {
        guard let raw = timeline_audio_library_catalog() else { return .init() }
        defer { timeline_audio_free_string(raw) }
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return (try? decoder.decode(CatalogLibrary.self, from: Data(bytes: raw, count: strlen(raw))))
            ?? .init()
    }

    struct EditorAudition: Encodable {
        enum Kind: String, Encodable { case note, beat }
        struct DrawNote: Encodable {
            let clip: UUID
            let note: UUID
        }
        let kind: Kind
        let track: UUID
        var pitch: UInt8?
        var held: Bool?
        var subtrack: UUID?
        var resolution: SoundDeskProject.Asset.BeatPattern.Resolution?
        var transpose: Int?
        var velocity: UInt8?
        var drawNote: DrawNote?
    }

    func auditionEditor(_ request: EditorAudition?) {
        if let request, let json = try? Self.encoded(request) {
            _ = json.withCString { timeline_audio_editor_audition(pointer, $0) }
        } else {
            _ = timeline_audio_editor_audition(pointer, nil)
        }
    }

    func releaseEditorAudition() { _ = timeline_audio_release_audition(pointer) }

    func auditionChord(_ chord: String?, on track: UUID?) {
        if let chord, let track {
            _ = track.uuidString.withCString { id in
                chord.withCString { timeline_audio_audition_chord(pointer, id, $0) }
            }
        } else {
            _ = timeline_audio_audition_chord(pointer, nil, nil)
        }
    }

    func changeHistory(redo: Bool) -> Bool { timeline_audio_history(pointer, redo) }
    func groupHistory(begin: Bool) -> Bool { timeline_audio_history_group(pointer, begin) }

    func takeHistory() async -> TimingReply? {
        await projectReply(timeline_audio_take_history(pointer))
    }

    private func projectReply(_ raw: UnsafeMutablePointer<CChar>?) async -> TimingReply? {
        guard let value = raw else { return nil }
        let data = Data(bytes: value, count: strlen(value))
        timeline_audio_free_string(value)
        return await Task.detached(priority: .userInitiated) {
            do {
                let decoder = JSONDecoder()
                decoder.keyDecodingStrategy = .convertFromSnakeCase
                let reply = try decoder.decode(TimingReply.self, from: data)
                return TimingReply(project: try reply.project?.prepared(), error: reply.error,
                                   processingChanged: reply.processingChanged)
            } catch {
                return TimingReply(project: nil, error: "Could not read the updated timeline project.")
            }
        }.value
    }

    func setLoop(_ enabled: Bool, range: ClosedRange<UInt64>) -> Bool {
        timeline_audio_loop(pointer, enabled, range.lowerBound, range.upperBound)
    }

    func setMetronome(_ enabled: Bool) -> Bool {
        timeline_audio_metronome(pointer, enabled)
    }

    func setMasterGain(_ gain: Double) -> Bool {
        timeline_audio_master_gain(pointer, Float(gain))
    }

    func mix(_ id: SoundDeskProject.Row.ID, _ control: TimelineAudioMix, _ value: Double) -> Bool {
        id.track.uuidString.withCString { track in
            if let row = id.subtrack {
                return row.uuidString.withCString {
                    timeline_audio_mix(pointer, track, $0, control, Float(value))
                }
            }
            return timeline_audio_mix(pointer, track, nil, control, Float(value))
        }
    }

    func preview(_ request: TimelineClipPlacement) -> TimelineClipPlacement.Reply? {
        guard let json = placementJSON(request) else { return nil }
        return json.withCString { decode(timeline_audio_preview_clips(pointer, $0)) }
    }

    func previewMIDIDraw(asset: UUID, note: SoundDeskProject.Asset.MIDI.Note) -> [SoundDeskProject.Asset.MIDI.Note]? {
        struct Request: Encodable {
            let asset: UUID
            let note: SoundDeskProject.Asset.MIDI.Note
        }
        guard let json = try? Self.encoded(Request(asset: asset, note: note)) else { return nil }
        return json.withCString { decode(timeline_audio_preview_midi_draw(pointer, $0)) }
    }

    func place(_ request: TimelineClipPlacement) -> Bool {
        guard let json = placementJSON(request) else { return false }
        return json.withCString { timeline_audio_place_clips(pointer, $0) }
    }

    func beatClipLengthBounds(_ clip: UUID) -> ClosedRange<UInt64>? {
        var minimum: UInt64 = 0
        var maximum: UInt64 = 0
        guard clip.uuidString.withCString({
            timeline_audio_beat_clip_length_bounds(pointer, $0, &minimum, &maximum)
        }) else { return nil }
        return minimum...maximum
    }

    func midiTrimBounds(_ clip: UUID, _ left: Bool) -> ClosedRange<UInt64>? {
        var minimum: UInt64 = 0
        var maximum: UInt64 = 0
        guard clip.uuidString.withCString({
            timeline_audio_midi_trim_bounds(pointer, $0, left, &minimum, &maximum)
        }), minimum <= maximum else { return nil }
        return minimum...maximum
    }

    func clipLoopBounds(_ clips: [UUID], _ left: Bool) -> ClosedRange<UInt64>? {
        guard let json = try? Self.encoded(clips) else { return nil }
        var minimum: UInt64 = 0
        var maximum: UInt64 = 0
        guard json.withCString({
            timeline_audio_clip_loop_bounds(pointer, $0, left, &minimum, &maximum)
        }), minimum <= maximum else { return nil }
        return minimum...maximum
    }

    func copyClips(_ selection: TimelineClipPlacement.ClipboardSelection) -> String? {
        guard let json = try? Self.encoded(selection),
              let token = json.withCString({ timeline_audio_copy_clips(pointer, $0) }) else { return nil }
        defer { timeline_audio_free_string(token) }
        return String(cString: token)
    }

    func canPasteClips(_ token: String) -> Bool {
        token.withCString { timeline_audio_can_paste_clips(pointer, $0) }
    }

    func pasteClips(_ token: String, to track: UUID?, at frame: UInt64) -> Bool {
        token.withCString { token in
            if let track {
                return track.uuidString.withCString { timeline_audio_paste_clips(pointer, token, $0, frame) }
            }
            return timeline_audio_paste_clips(pointer, token, nil, frame)
        }
    }

    struct TransientReply: Decodable {
        struct Marker: Decodable {
            let frame: UInt64
            let period: UInt64?
        }
        let markers: [String: [Marker]]
        let error: String?
        var sourceTempo: String? = nil
        var crossfadeLimits: [UInt64]? = nil
    }

    struct AudioAnalysis: Encodable {
        let clips: [UUID]
        var focusClip: UUID? = nil
        var tempoAsset: UUID? = nil
    }

    func analyzeAudio(_ request: AudioAnalysis) async -> TransientReply? {
        // The native worker owns one analysis revision. The inspector and the
        // waveform editor can both ask for analysis while they are visible.
        if audioAnalysisInFlight {
            await withCheckedContinuation { audioAnalysisWaiters.append($0) }
        } else {
            audioAnalysisInFlight = true
        }
        defer {
            if audioAnalysisWaiters.isEmpty { audioAnalysisInFlight = false }
            else { audioAnalysisWaiters.removeFirst().resume() }
        }
        guard !Task.isCancelled else { return nil }
        guard let json = try? Self.encoded(request) else { return nil }
        let revision = json.withCString { timeline_audio_analyze_transients(pointer, $0) }
        guard revision != 0 else { return nil }
        defer { timeline_audio_cancel_transients(pointer, revision) }
        while !Task.isCancelled {
            if let reply: TransientReply = decode(timeline_audio_take_transients(pointer, revision)) { return reply }
            try? await Task.sleep(for: .milliseconds(35))
        }
        return nil
    }

    func retainAudioAccess(_ url: URL) { handle.importedURLs.append(url) }

    final class FileProbe: @unchecked Sendable {
        struct Result: Decodable, Sendable {
            let frames: UInt64?
            let waveform: SoundDeskProject.Waveform?
            let error: String?
        }

        private let handle: OpaquePointer?
        private let result: Result
        var frames: UInt64? { result.frames }
        var waveform: SoundDeskProject.Waveform? { result.waveform }
        var error: String? { result.error }

        init(_ result: Result, handle: OpaquePointer? = nil) {
            self.result = result
            self.handle = handle
        }

        deinit {
            if let handle { timeline_audio_file_probe_free(handle) }
        }
    }

    nonisolated static func probeAudioFile(_ url: URL, sampleRate: UInt32) async -> FileProbe? {
        await Task.detached(priority: .utility) {
            let accessed = url.startAccessingSecurityScopedResource()
            defer { if accessed { url.stopAccessingSecurityScopedResource() } }
            return url.path.withCString { path in
                guard let handle = timeline_audio_probe_file(path, sampleRate) else { return nil }
                let value = timeline_audio_file_probe_result(handle)!
                let decoder = JSONDecoder()
                decoder.keyDecodingStrategy = .convertFromSnakeCase
                guard let result = try? decoder.decode(FileProbe.Result.self, from: Data(bytes: value, count: strlen(value))) else {
                    timeline_audio_file_probe_free(handle)
                    return nil
                }
                return FileProbe(result, handle: handle)
            }
        }.value
    }

    func importAudio(_ url: URL, using request: TimelineClipPlacement, prepared: FileProbe? = nil) -> Bool {
        let accessed = url.startAccessingSecurityScopedResource()
        if place(request) {
            pendingFileProbe = prepared
            if accessed { handle.importedURLs.append(url) }
            return true
        }
        if accessed { url.stopAccessingSecurityScopedResource() }
        return false
    }

    func canPerform(_ request: TimelineClipCommandRequest) -> Bool {
        guard let json = try? Self.encoded(request) else { return false }
        return json.withCString { timeline_audio_clip_command_enabled(pointer, $0) }
    }

    func takeClipEdit() -> TimelineClipPlacement.Reply? {
        let reply: TimelineClipPlacement.Reply? = decode(timeline_audio_take_clip_edit(pointer))
        if reply != nil { pendingFileProbe = nil }
        return reply
    }

    func editTracks(_ request: TrackEdit) -> Bool {
        guard let json = try? Self.encoded(request) else { return false }
        return json.withCString { timeline_audio_move_tracks(pointer, $0) }
    }

    func takeTrackMove() -> TrackMoveReply? {
        decode(timeline_audio_take_track_move(pointer))
    }

    struct EditorColumns {
        let channels: [ArraySlice<TimelineEditorPeak>]
        let pending: Bool
    }

    func editorColumns(_ clip: SoundDeskProject.Clip, columns: Range<Int>, framesPerPoint: Double) -> EditorColumns? {
        guard !columns.isEmpty, columns.lowerBound >= 0 else { return nil }
        let window = TimelineEditorWindow(offset: clip.sourceOffsetFrame ?? 0, length: clip.lengthFrames,
            cycle: clip.repeat?.lengthFrames ?? 0, phase: clip.repeat?.phaseFrame ?? 0,
            source_frames: clip.stretch?.sourceFrames ?? 0, output_frames: clip.stretch?.outputFrames ?? 0,
            reversed: clip.reversed == true, transpose: Int8(clamping: clip.transpose ?? 0))
        var peaks = [TimelineEditorPeak](repeating: .init(), count: columns.count * 2)
        var pending = false
        let count = timeline_audio_editor_columns(pointer, clip.assetId.uuidString, window, columns.lowerBound,
                                                  framesPerPoint, columns.count, &peaks, &pending)
        guard count > 0 else { return nil }
        return EditorColumns(channels: (0..<count).map { channel in
            peaks[(channel * columns.count)..<((channel + 1) * columns.count)]
        }, pending: pending)
    }

    func takeWaveforms() async -> [UUID: SoundDeskProject.Waveform] {
        guard let payload = waveformPayload() else { return [:] }
        return await Task.detached(priority: .userInitiated) {
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            let sources = try? decoder.decode([String: SoundDeskProject.Waveform].self, from: payload)
            return (sources ?? [:]).reduce(into: [:]) { waveforms, source in
                if let id = UUID(uuidString: source.key) {
                    waveforms[id] = source.value
                }
            }
        }.value
    }

    private func waveformPayload() -> Data? {
        guard let value = timeline_audio_take_waveforms(pointer) else { return nil }
        defer { timeline_audio_free_string(value) }
        return Data(bytes: value, count: strlen(value))
    }

    private func placementJSON(_ request: TimelineClipPlacement) -> String? {
        try? Self.encoded(request)
    }

    private static func encoded(_ value: some Encodable) throws -> String {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        return String(decoding: try encoder.encode(value), as: UTF8.self)
    }

    private func decode<T: Decodable>(_ value: UnsafeMutablePointer<CChar>?) -> T? {
        guard let value else { return nil }
        defer { timeline_audio_free_string(value) }
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(T.self, from: Data(String(cString: value).utf8))
    }

    func meter(for id: UUID? = nil) -> Levels {
        let reading = if let id {
            id.uuidString.withCString { timeline_audio_meter(pointer, $0) }
        } else {
            timeline_audio_meter(pointer, nil)
        }
        return Levels(left: reading.left, right: reading.right, heldLeft: reading.held_left,
                      heldRight: reading.held_right, clipped: reading.clipped)
    }

    func resetMeter(for id: UUID? = nil) -> Bool {
        if let id {
            return id.uuidString.withCString { timeline_audio_reset_meter(pointer, $0) }
        }
        return timeline_audio_reset_meter(pointer, nil)
    }

    func monitorInstrument(_ track: UUID?) {
        if let track { track.uuidString.withCString { timeline_audio_monitor_instrument(pointer, $0) } }
        else { timeline_audio_monitor_instrument(pointer, nil) }
    }

    func layerMeter(_ layer: UUID, track: UUID) -> Levels {
        let reading = track.uuidString.withCString { owner in
            layer.uuidString.withCString { timeline_audio_layer_meter(pointer, owner, $0) }
        }
        return .init(left: reading.left, right: reading.right, heldLeft: reading.held_left,
                     heldRight: reading.held_right, clipped: reading.clipped)
    }

    func resetLayerMeter(_ layer: UUID, track: UUID) -> Bool {
        track.uuidString.withCString { owner in
            layer.uuidString.withCString { timeline_audio_reset_layer_meter(pointer, owner, $0) }
        }
    }

    func effectInputMeter(track: UUID?, layer: UUID?) -> Levels {
        let reading = withEffectMeterTarget(track: track, layer: layer) {
            timeline_audio_effect_input_meter(pointer, $0, $1)
        }
        return .init(left: reading.left, right: reading.right, heldLeft: reading.held_left,
                     heldRight: reading.held_right, clipped: reading.clipped)
    }

    func resetEffectInputMeter(track: UUID?, layer: UUID?) {
        _ = withEffectMeterTarget(track: track, layer: layer) {
            timeline_audio_reset_effect_input_meter(pointer, $0, $1)
        }
    }

    private func withEffectMeterTarget<T>(
        track: UUID?, layer: UUID?,
        _ body: (UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> T
    ) -> T {
        guard let track else { return body(nil, nil) }
        return track.uuidString.withCString { owner in
            guard let layer else { return body(owner, nil) }
            return layer.uuidString.withCString { body(owner, $0) }
        }
    }

    func takeError() -> String? {
        guard let error = timeline_audio_take_error(pointer) else { return nil }
        defer { timeline_audio_free_string(error) }
        return String(cString: error)
    }
}
