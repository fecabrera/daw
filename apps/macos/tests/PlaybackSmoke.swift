import AVFoundation
import CoreMIDI
import Darwin
import Foundation
import Observation
import Synchronization

@main
@MainActor
struct PlaybackSmoke {
    struct Failure: LocalizedError {
        let message: String
        var errorDescription: String? { message }
    }

    private static let recoveryDirectory = FileManager.default.temporaryDirectory
        .appending(path: "sounddesk-playback-recovery-\(UUID())", directoryHint: .isDirectory)

    private static func playbackFixture(manifest: URL?, accessURL: URL?,
                                        demoQuality: AudioPreferences.Quality? = nil,
                                        recoveryRoot: URL? = nil,
                                        transport: TransportPreferences = .init()) throws -> SoundDeskPlayback {
        try SoundDeskPlayback(manifest: manifest, accessURL: accessURL, demoQuality: demoQuality,
                             recoveryRoot: recoveryRoot ?? recoveryDirectory.appending(path: UUID().uuidString),
                             transport: transport)
    }

    private static func checkRecordingReadings() throws {
        let readings = RecordingReadings()
        let changes = Mutex(0)
        func observe() {
            withObservationTracking {
                _ = readings.preview
                _ = readings.head
                _ = readings.inputPeaks
            } onChange: {
                changes.withLock { $0 += 1 }
            }
        }
        observe()
        readings.clear()
        try check(changes.withLock { $0 } == 0, "An idle recording poll must not invalidate the take view")
        let track = UUID()
        let preview = AudioRecording.Preview(start: 12, audio: nil, midi: [], sealedAt: nil)
        readings.update(frame: 24, preview: preview, inputPeaks: [track: 0.5])
        try check(changes.withLock { $0 } == 1 && readings.preview?.start == 12,
                  "The first take must publish its preview")
        observe()
        readings.update(frame: 20, preview: nil, inputPeaks: [track: 0.5])
        try check(changes.withLock { $0 } == 1 && readings.head == 24 && readings.inputPeaks[track] == 0.5,
                  "An unchanged sample must keep its preview and visible input level")
        readings.clear()
        try check(changes.withLock { $0 } == 2 && readings.preview == nil
                  && readings.head == 0 && readings.inputPeaks.isEmpty, "The final take clear must publish once")
        observe()
        readings.clear()
        try check(changes.withLock { $0 } == 2, "Repeated finalization polls must keep the clear state idle")
    }

    private static func checkSidechainPresentation() throws {
        let presentation = SidechainResponse.Presentation()
        let start = Date(timeIntervalSinceReferenceDate: 1)
        func sample(_ input: Double, _ peakInput: Double) -> SoundDeskPlayback.SidechainReading {
            .init(input: input, value: 0.5, peakInput: peakInput, peakValue: 0.9)
        }
        func target(_ reading: SoundDeskPlayback.SidechainReading) -> CGPoint? {
            CGPoint(x: reading.input, y: reading.value)
        }
        presentation.publish(sample(0, 0.8), at: start, snap: false, target: target)
        presentation.publish(sample(1, 0.8), at: start.addingTimeInterval(0.01), snap: false, target: target)
        guard let moving = presentation.marker else {
            throw Failure(message: "Start a live Sidechain marker transition")
        }
        try check(moving.start != moving.target, "A changed input moves the Sidechain marker")

        presentation.publish(sample(1, 0.9), at: start.addingTimeInterval(0.4), snap: false, target: target)
        guard let settled = presentation.marker else {
            throw Failure(message: "Keep the settled Sidechain marker visible")
        }
        try check(settled.start == moving.target && settled.target == moving.target,
                  "Changing peak text must allow the marker animation to stop at its exact target")

        let changes = Mutex(0)
        withObservationTracking {
            _ = presentation.values
        } onChange: {
            changes.withLock { $0 += 1 }
        }
        presentation.publish(sample(1, 0.91), at: start.addingTimeInterval(0.41), snap: false, target: target)
        try check(changes.withLock { $0 } == 0, "The same formatted peak does not invalidate Sidechain readouts")
        presentation.publish(nil, at: start.addingTimeInterval(0.42), snap: false, target: target)
        try check(changes.withLock { $0 } == 1 && presentation.marker == nil,
                  "Remove both the Sidechain marker and values when the source clears")
    }

    static func main() async throws {
        defer { try? FileManager.default.removeItem(at: recoveryDirectory) }
        if CommandLine.arguments[1] == "--live-note-pitch" {
            try await checkLiveNotePitch()
            print("Live MIDI pitch smoke check passed.")
            return
        }
        if CommandLine.arguments[1] == "--crash-recovery-fixture" {
            let root = URL(filePath: CommandLine.arguments[2], directoryHint: .isDirectory)
            try await makeRecoveryFixture(root, saveFirst: CommandLine.arguments[3] == "saved")
            return
        }
        if CommandLine.arguments[1] == "--stem-model" {
            let manifest = URL(filePath: CommandLine.arguments[2])
            for model in CommandLine.arguments.dropFirst(3) {
                let names = try await checkStemSeparation(manifest, model: model)
                print("Stem separation passed for \(URL(filePath: model).lastPathComponent) (\(names.count) stems).")
            }
            return
        }
        let deadline = DispatchWorkItem {
            FileHandle.standardError.write(Data("Native smoke failed: Playback smoke exceeded five minutes.\n".utf8))
            exit(EXIT_FAILURE)
        }
        if ProcessInfo.processInfo.environment["DAW_PLAYBACK_SMOKE_DEADLINE"] == "1" {
            DispatchQueue.global().asyncAfter(deadline: .now() + .seconds(300), execute: deadline)
        }
        defer { deadline.cancel() }

        try checkRecordingReadings()
        try checkSidechainPresentation()
        try checkExportDefaults()
        try checkCrossfadeShading()
        try checkThemeCatalog()
        try await checkSeparationValidationShutdown()
        let manifest = URL(fileURLWithPath: CommandLine.arguments[1])
        let original = try Data(contentsOf: manifest)
        let project = try await SoundDeskProject.load(manifest)
        smokeStep("Prepare the project and device catalog")
        try await checkAudioDefaults(manifest)
        smokeStep("Finder and Sampler input")
        try await checkFinderDrop(manifest)
        try await checkLayerSampleClip(manifest)
        smokeStep("Recording and input monitoring")
        try await checkRecording()
        smokeStep("Crash recovery")
        try await checkCrashRecovery()
        smokeStep("Live MIDI note pitch")
        try await checkLiveNotePitch()
        smokeStep("Transport, metering and device changes")
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)

        try await wait(for: "prepared project", in: playback) { playback.status.ready }
        let waveforms = await playback.takeWaveforms()
        try check(waveforms.count == 4 && waveforms.values.allSatisfy { $0.channels.count == 2 },
                  "Publish the demo stereo source previews")
        let audioClips = project.tracks.flatMap(\.clips)
        let transients = await playback.analyzeAudio(.init(clips: audioClips.map(\.id), focusClip: audioClips.first?.id,
                                                           tempoAsset: audioClips.first?.assetId))
        try check(transients?.error == nil && transients?.markers.count == audioClips.count
            && transients?.markers.values.contains(where: { !$0.isEmpty }) == true,
                  "Analyze demo audio transients on the editor worker")
        try check(transients?.sourceTempo != nil && transients?.crossfadeLimits?.count == 2,
                  "Return source tempo and both crossfade limits for the Clip options panel")
        for clip in audioClips {
            let markers = transients?.markers[clip.id.uuidString.lowercased()] ?? []
            try check(markers.allSatisfy { $0.frame < clip.lengthFrames && $0.period == nil },
                      "Map transient frames into the visible, unlooped clip")
        }
        async let markerAnalysis = playback.analyzeAudio(.init(clips: audioClips.map(\.id)))
        async let optionAnalysis = playback.analyzeAudio(.init(clips: [], focusClip: audioClips.first?.id,
                                                               tempoAsset: audioClips.first?.assetId))
        let (markers, options) = await (markerAnalysis, optionAnalysis)
        try check(markers?.markers.count == audioClips.count && markers?.sourceTempo == nil,
                  "Analyze the waveform without an options target")
        try check(options?.markers.isEmpty == true && options?.sourceTempo == transients?.sourceTempo
            && options?.crossfadeLimits == transients?.crossfadeLimits,
                  "Analyze clip settings without requesting waveform markers")
        let anchor = UInt64(project.sampleRateHz) / 4
        let end = anchor * 3
        try check(playback.setMasterGain(-12), "Queue Master Gain")
        try check(playback.setLoop(true, range: anchor...end), "Queue loop")
        try check(playback.seek(anchor), "Queue seek")
        try await wait(for: "stopped seek", in: playback) { playback.status.frame == anchor }
        try check(playback.toggle(), "Queue Play")

        let bass = project.tracks[0].id
        try await wait(for: "engine clock and stereo meters", in: playback) {
            let status = playback.status
            return status.playing && status.frame > anchor &&
                playback.meter().left > 0 && playback.meter(for: bass).right > 0
        }

        try check(playback.refreshMIDIDevices(), "Refresh the native MIDI catalog")
        let channel = try await playback.setMIDI(.init(channel: 3, recordingOffsetMs: 500))
        try check(channel.error == nil && channel.preferences.channel == 3 && channel.preferences.recordingOffsetMs == 200,
                  "Apply the MIDI channel and clamp the recording offset")
        let missing = "Missing MIDI test port " + UUID().uuidString
        let disconnected = try await playback.setMIDI(.init(device: missing, recordingOffsetMs: -500))
        try check(disconnected.error != nil && disconnected.preferences.device == nil &&
                  disconnected.preferences.recordingOffsetMs == -200 &&
                  playback.midiStatus?.missingDevice == missing && playback.midiStatus?.connected == false,
                  "A confirmed missing MIDI device becomes Off")
        let off = try await playback.setMIDI(.init())
        try check(off.error == nil && playback.midiStatus?.missingDevice == nil, "Explicit Off clears the missing-device state")
        playback.panicMIDI()
        try check(playback.status.playing, "MIDI settings and Panic leave playback running")

        let unavailable = AudioPreferences.Device(name: "Unavailable " + UUID().uuidString, occurrence: 0)
        try await playback.setDevices(.init(inputDevice: unavailable))
        try check(playback.status.playing, "Saving the input device leaves playback running")
        do {
            try await playback.setDevices(.init(outputDevice: unavailable))
            throw Failure(message: "The missing output device was accepted")
        } catch is AudioPreferences.Error {
            try check(playback.status.playing, "A failed output change leaves playback running")
        }

        var last = playback.status.frame
        try await wait(for: "loop wrap", in: playback) {
            let frame = playback.status.frame
            defer { last = frame }
            return frame < last && frame >= anchor && frame < end
        }

        try check(playback.setMasterGain(-1000), "Queue silent Master Gain")
        try await wait(for: "Master Gain", in: playback) {
            playback.meter().left < 0.0001 && playback.meter(for: bass).left > 0.001
        }
        let bassRow = SoundDeskProject.Row.ID(track: bass)
        try check(playback.mix(bassRow, TimelineAudioGain, 48), "Overload Bass with Master silenced")
        try await wait(for: "latched Bass clipping", in: playback) {
            let meter = playback.meter(for: bass)
            return meter.clipped && max(meter.heldLeft, meter.heldRight) > 1
        }
        try check(playback.mix(bassRow, TimelineAudioGain, project.tracks[0].gainDb ?? 0), "Restore Bass Gain")
        try await wait(for: "Bass returns below clipping", in: playback) {
            let meter = playback.meter(for: bass)
            return meter.left < 1 && meter.right < 1 && meter.clipped
        }
        try check(playback.setMasterGain(-12), "Restore Master Gain")
        try check(playback.mix(bassRow, TimelineAudioMute, 1), "Queue mute")
        try await wait(for: "track mute", in: playback) {
            playback.meter(for: bass).left < 0.0001 && playback.meter().left > 0
        }
        try check(playback.toggle(), "Queue Pause")
        try await wait(for: "paused transport with latched peaks", in: playback) {
            let master = playback.meter()
            let track = playback.meter(for: bass)
            return !playback.status.playing && master.left == 0 && master.right == 0
                && master.heldLeft > 0 && master.heldRight > 0 && track.clipped
        }
        let heldMaster = playback.meter()
        try check(playback.resetMeter(for: bass), "Reset both Bass peaks and clipping")
        try await wait(for: "Bass meter reset", in: playback) { playback.meter(for: bass) == .init() }
        try check(playback.meter() == heldMaster, "A track meter reset leaves Master peaks intact")
        try check(playback.resetMeter(), "Reset both Master peaks")
        try await wait(for: "Master meter reset", in: playback) { playback.meter() == .init() }
        let paused = playback.status.frame
        try await Task.sleep(for: .milliseconds(70))
        try check(playback.status.frame == paused, "Pause must hold the playhead")

        try check(playback.stop(), "Queue Stop")
        try await wait(for: "return to playback start", in: playback) { playback.status.frame == anchor }
        try check(playback.stop(), "Queue return to origin")
        try await wait(for: "return to origin", in: playback) { playback.status.frame == 0 }

        try check(playback.setLoop(false, range: anchor...end), "Disable loop")
        try check(playback.setMetronome(true), "Enable metronome")
        try check(playback.seek(project.lastFrame + UInt64(project.sampleRateHz) * 2), "Seek past clips")
        try check(playback.toggle(), "Play past clips")
        try await wait(for: "metronome signal in silence", in: playback) {
            playback.status.playing && playback.meter().left > 0.001
        }
        try check(playback.pause(), "Pause explicitly")
        try await wait(for: "explicit pause", in: playback) { !playback.status.playing }
        smokeStep("Clip placement")
        try await checkPlacement(project, waveforms: waveforms, in: playback)
        smokeStep("Timing edits")
        try await checkTimingEdits(manifest, project: project)
        smokeStep("Arrangement edits")
        try await checkArrangementEdits(manifest, rate: UInt64(project.sampleRateHz))
        smokeStep("Catalog and unit editing")
        try await checkCatalogs(manifest, project: project)
        smokeStep("Clip commands")
        try await checkClipCommands(manifest, project: project)
        smokeStep("Whole clip clipboard")
        try await checkWholeClipClipboard(manifest)
        if CommandLine.arguments.count > 2 {
            smokeStep("Stem separation")
            _ = try await checkStemSeparation(manifest, model: CommandLine.arguments[2], expectedCount: 4)
        }
        smokeStep("History")
        try await checkHistory(manifest, project: project)
        smokeStep("Mixer sends")
        try await checkMixerSends(manifest, project: project)
        smokeStep("Document commands")
        try await checkDocumentCommands(manifest)
        smokeStep("Project waveforms")
        try await checkOpenedProjectWaveforms(manifest, project: project, original: original)
        try check(Data(contentsOf: manifest) == original, "Playback must preserve the project manifest")
        print("Timeline playback smoke checks passed.")
    }

    private static func smokeStep(_ name: String) {
        FileHandle.standardError.write(Data("Native playback stage: \(name)\n".utf8))
    }

    private static func checkExportDefaults() throws {
        var settings = ExportSettings()
        try check(settings.outputRate(96_000) == 96_000, "Default WAV export to the project rate")
        settings.format = .aac
        try check(settings.outputRate(96_000) == 48_000, "Use the supported fallback for AAC")
        settings.sampleRateHz = 44_100
        try check(settings.outputRate(96_000) == 44_100, "Reuse the accepted export rate")
        settings.format = .wav
        try check(settings.outputRate(192_000) == 44_100, "Reuse the export rate across projects")
    }

    private static func checkThemeCatalog() throws {
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let folder = root.appending(path: "themes")
        let source = root.appending(path: "theme.json")
        let document = ##"{"version":1,"id":"user.studio","name":"Studio","base":"dark","colors":{"panel":"#101112","piano_white_key_pressed":"#C3E157"}}"##
        try document.write(to: source, atomically: true, encoding: .utf8)

        func request(_ value: [String: String]) throws -> [String: Any] {
            let request = String(decoding: try JSONEncoder().encode(value), as: UTF8.self)
            guard let raw = folder.path.withCString({ path in request.withCString { timeline_themes(path, $0) } }) else {
                throw Failure(message: "Read theme catalog reply")
            }
            defer { timeline_audio_free_string(raw) }
            return try JSONSerialization.jsonObject(with: Data(bytes: raw, count: strlen(raw))) as? [String: Any] ?? [:]
        }

        let imported = try request(["operation": "import", "source": source.path])
        try check(imported["imported"] as? String == "user.studio", "Import the validated theme")
        let path = try request(["operation": "edit", "id": "user.studio"])["file"] as? String
        let file = folder.appending(path: "user.studio.json")
        try check(path == file.path, "Edit the installed file")
        let edited = document.replacingOccurrences(of: "#101112", with: "#1C2732")
        try edited.write(to: file, atomically: true, encoding: .utf8)
        let response = try request(["operation": "scan"])
        let entries = response["entries"] as? [[String: Any]]
        let studio = entries?.first { $0["id"] as? String == "user.studio" }
        let colors = studio?["colors"] as? [String: UInt32]
        try check(studio?["base"] as? String == "dark" && colors?["panel"] == 0x1C2732
                  && colors?["piano_white_key_pressed"] == 0xC3E157,
                  "Refresh the edited panel and piano key colors")
    }

    private static func checkRecording() async throws {
        let sourceName = "SoundDesk recording test \(UUID())"
        let midi1 = MIDIProtocolID(rawValue: 1)!
        var client: MIDIClientRef = 0
        var source: MIDIEndpointRef = 0
        try check(MIDIClientCreateWithBlock(sourceName as CFString, &client, { _ in }) == 0,
                  "Open a CoreMIDI test client")
        defer { MIDIClientDispose(client) }
        try check(MIDISourceCreateWithProtocol(client, sourceName as CFString, midi1, &source) == 0,
                  "Open a temporary virtual MIDI source")
        defer { MIDIEndpointDispose(source) }

        func send(_ status: UInt8, pitch: UInt8, velocity: UInt8) throws {
            var list = MIDIEventList()
            var word = 0x2000_0000 | UInt32(status) << 16 | UInt32(pitch) << 8 | UInt32(velocity)
            try withUnsafeMutablePointer(to: &list) { address in
                let packet = MIDIEventListInit(address, midi1)
                _ = MIDIEventListAdd(address, MemoryLayout<MIDIEventList>.size, packet, 0, 1, &word)
                try check(MIDIReceivedEventList(source, address) == 0, "Send a virtual MIDI event")
            }
        }

        let playback = try playbackFixture(manifest: nil, accessURL: nil)
        let project = try await playback.loadDocument()
        try await wait(for: "recording storage", in: playback) { playback.status.recording_ready }
        var tracks: [UUID] = []
        for _ in 0..<3 {
            try check(playback.editTracks(.init(operation: .add, kind: "midi")), "Create a MIDI track")
            try await wait(for: "MIDI track", in: playback) {
                if let id = playback.takeTrackMove()?.selection?.first?.track {
                    tracks.append(id)
                    return true
                }
                return false
            }
        }
        let origin = UInt64(project.sampleRateHz)
        try check(playback.seek(origin), "Seek to the test recording origin")
        try await wait(for: "recording origin", in: playback) { playback.status.frame == origin }
        var port: String?
        try await wait(for: "virtual MIDI port", in: playback) {
            port = playback.midiStatus?.devices.first { $0.name == sourceName }?.id
            return port != nil
        }
        let device = try await playback.setMIDI(.init(device: port))
        try check(device.error == nil, "Connect to all channels of the test device")

        let midiCatalog = SoundDeskPlayback.catalogs()
        guard let defaults = midiCatalog.midiOptionsDefaults else { throw Failure(message: "Missing Rust MIDI defaults") }
        func changeInput(_ id: UUID, channel: Int?, mode: SoundDeskProject.Track.MIDIInput.Monitor) async throws {
            var options = defaults
            options.inputChannel = channel
            options.monitor = mode
            try check(playback.editTracks(.init(operation: .midiInput, trackId: id, midiInput: options)),
                      "Queue per-track MIDI input edit")
            var reply: SoundDeskPlayback.TrackMoveReply?
            try await wait(for: "MIDI input edit", in: playback) {
                reply = playback.takeTrackMove()
                return reply != nil
            }
            let input = reply?.tracks?.first { $0.id == id }?.midiOptions
            try check(reply?.error == nil && input?.inputChannel == channel && input?.monitor == mode,
                      "Publish the saved channel and monitor mode")
        }

        try await changeInput(tracks[0], channel: 3, mode: .on)
        try await changeInput(tracks[1], channel: 3, mode: .off)
        let probe = ContinuousClock()
        let monitorDeadline = probe.now + .seconds(5)
        while playback.meter(for: tracks[0]).left < 0.001 {
            try check(probe.now < monitorDeadline, "Monitor On opens stopped playback without a selected or armed track")
            try send(0x83, pitch: 61, velocity: 0)
            try send(0x93, pitch: 61, velocity: 100)
            try await Task.sleep(for: .milliseconds(100))
        }
        try check(playback.meter(for: tracks[2]).heldLeft == 0, "Monitor Auto stays silent without a target")
        playback.setMIDITargets([tracks[2]])
        let secondMonitorDeadline = probe.now + .seconds(5)
        while playback.meter(for: tracks[2]).left < 0.001 {
            try check(probe.now < secondMonitorDeadline, "Start both MIDI monitors")
            try send(0x83, pitch: 61, velocity: 0)
            try send(0x93, pitch: 61, velocity: 100)
            try await Task.sleep(for: .milliseconds(100))
        }
        try await changeInput(tracks[0], channel: 3, mode: .off)
        try await wait(for: "Monitor Off releases a held note", in: playback) {
            playback.meter(for: tracks[0]).left < 0.00001
        }
        try check(playback.meter(for: tracks[2]).left > 0.001, "Preserve a held note on another track")
        try send(0x83, pitch: 61, velocity: 0)
        try await changeInput(tracks[0], channel: 3, mode: .on)
        try check(playback.resetMeter(for: tracks[0]), "Reset the unarmed monitor peak")
        try await wait(for: "cleared monitor peak", in: playback) { playback.meter(for: tracks[0]).heldLeft == 0 }
        try send(0x92, pitch: 64, velocity: 100)
        try await Task.sleep(for: .milliseconds(150))
        try check(playback.meter(for: tracks[0]).heldLeft == 0, "Track channel filtering rejects a different channel")
        try send(0x82, pitch: 64, velocity: 0)

        playback.setMIDITargets([tracks[1], tracks[2]])
        let routeDeadline = probe.now + .seconds(5)
        while playback.meter(for: tracks[2]).left < 0.001 {
            try check(probe.now < routeDeadline, "Monitor Auto follows the input target")
            try send(0x83, pitch: 62, velocity: 0)
            try send(0x93, pitch: 62, velocity: 100)
            try await Task.sleep(for: .milliseconds(100))
        }
        try check(playback.meter(for: tracks[1]).heldLeft == 0, "Monitor Off keeps an armed track silent")
        try check(!playback.status.playing && playback.status.frame == origin, "Live monitoring holds the stopped playhead")
        try send(0x83, pitch: 62, velocity: 0)

        let armed = Set(tracks.prefix(2))
        let request = AudioRecording.Request(selected: tracks[2], armed: armed, inputRoutes: [], countInBars: 1)
        try check(playback.record(request), "Start a count-in for two explicitly armed tracks")
        try await wait(for: "take preflight", in: playback) { playback.status.recording }
        try send(0x93, pitch: 56, velocity: 90)
        try await Task.sleep(for: .milliseconds(180))
        try check(playback.status.frame == origin && !playback.status.playing && playback.takeRecordingPreview() == nil,
                  "Count-in holds the origin and keeps pre-start attacks out of the preview")
        try await wait(for: "callback-authoritative take start", in: playback) {
            playback.status.playing && playback.status.frame > origin
        }
        try send(0x83, pitch: 56, velocity: 0)
        try send(0x92, pitch: 57, velocity: 90)
        try send(0x93, pitch: 69, velocity: 100)
        try await wait(for: "held note preview on both armed tracks", in: playback) {
            guard let preview = playback.takeRecordingPreview(), preview.start == origin else { return false }
            return Set(preview.midi.filter { $0.notes.contains(where: { $0.pitch == 69 && $0.held }) }.map(\.track)) == armed
        }
        try send(0x83, pitch: 69, velocity: 0)
        try check(playback.record(request), "Seal the take while playback continues")
        var take: AudioRecording.Reply?
        try await wait(for: "whole take publication", in: playback) {
            take = await playback.takeRecordingReply()
            return take != nil
        }
        guard let projectAfterTake = take?.project else { throw Failure(message: "No recorded project") }
        let clips = projectAfterTake.tracks.filter { armed.contains($0.id) }.flatMap(\.clips)
        let notes = clips.compactMap { clip in projectAfterTake.assets.first { $0.id == clip.assetId }?.midiPattern?.notes }
        try check(playback.status.playing && clips.count == 2 && clips.allSatisfy { $0.startFrame == origin },
                  "Commit both clips at one origin and keep playback running")
        try check(notes.count == 2 && notes.allSatisfy { $0.count == 1 && $0[0].pitch == 69 },
                  "Both arms record the selected channel, including the silent Monitor Off track")
        try check(projectAfterTake.tracks.first { $0.id == tracks[2] }?.clips.isEmpty == true,
                  "Explicit arms take priority over the selected MIDI track")
        try check(playback.changeHistory(redo: false), "Undo the whole recorded take")
        try await wait(for: "one-step take undo", in: playback) {
            let reply = await playback.takeHistory()
            return reply?.project?.tracks.allSatisfy { $0.clips.isEmpty } == true
        }

        let fallback = AudioRecording.Request(selected: tracks[2], armed: [], inputRoutes: [], countInBars: 4)
        try check(playback.record(fallback), "Record into the selected MIDI track during playback")
        try await wait(for: "recording skips count-in during playback", in: playback) {
            playback.takeRecordingPreview()?.midi.contains(where: { $0.track == tracks[2] }) == true
        }
        try send(0x93, pitch: 74, velocity: 95)
        try await wait(for: "selected track recording", in: playback) {
            playback.takeRecordingPreview()?.midi.first?.notes.contains(where: { $0.pitch == 74 }) == true
        }
        try check(playback.pause(), "Pause and seal a held note")
        var pausedTake: AudioRecording.Reply?
        try await wait(for: "paused take with a closed note", in: playback) {
            if let result = await playback.takeRecordingReply() { pausedTake = result }
            return !playback.status.playing && pausedTake?.project.tracks.first { $0.id == tracks[2] }?.clips.count == 1
        }

        let parent = FileManager.default.temporaryDirectory
            .appending(path: "sounddesk-midi-input-\(UUID())", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: parent) }
        let saved = try await playback.saveAs(parent: parent, name: "MIDI Routing")
        if let folder = saved.folder {
            let manifest = URL(filePath: folder).appending(path: "project.json")
            let reopened = try await SoundDeskProject.load(manifest)
            let on = reopened.tracks.first { $0.id == tracks[0] }?.midiOptions
            let off = reopened.tracks.first { $0.id == tracks[1] }?.midiOptions
            try check(on?.monitor == .on && off?.monitor == .off && on?.inputChannel == 3 && off?.inputChannel == 3,
                      "Save and reopen the independent per-track MIDI choices")
        } else {
            throw Failure(message: "Missing saved MIDI routing project")
        }

        let unavailable = AudioPreferences.Device(name: "Missing recording input \(UUID())", occurrence: 0)
        try await playback.setDevices(.init(inputDevice: unavailable))
        try check(playback.editTracks(.init(operation: .add, kind: "audio")), "Create an audio track")
        var audioTrack: UUID?
        try await wait(for: "audio recording destination", in: playback) {
            audioTrack = playback.takeTrackMove()?.selection?.first?.track
            return audioTrack != nil
        }
        let before = try await playback.loadDocument()
        let audio = AudioRecording.Request(selected: audioTrack, armed: [], inputRoutes: [], countInBars: 0)
        try check(playback.record(audio), "Try to record from the missing audio input")
        let clock = ContinuousClock()
        let deadline = clock.now + .seconds(8)
        var inputError: String?
        while clock.now < deadline && (inputError == nil || playback.status.recording) {
            if let error = playback.takeError() { inputError = error }
            try await Task.sleep(for: .milliseconds(10))
        }
        try check(inputError != nil && !playback.status.recording, "Report unavailable input and leave record mode")
        let after = try await playback.loadDocument()
        try check(after.tracks.flatMap(\.clips) == before.tracks.flatMap(\.clips) && !playback.status.playing,
                  "Failed input preflight leaves the project and transport unchanged")
    }

    private static func checkMixerSends(_ manifest: URL, project: SoundDeskProject) async throws {
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "Mixer project", in: playback) { playback.status.ready }
        let source = project.tracks[0].id
        let originalReturns = project.tracks.filter { $0.kind == "return" }
        func edit(_ request: TrackEdit) async throws -> [SoundDeskProject.Track] {
            try check(playback.editTracks(request), "Queue Mixer edit")
            var reply: SoundDeskPlayback.TrackMoveReply?
            try await wait(for: "Mixer edit", in: playback) {
                reply = playback.takeTrackMove()
                return reply != nil
            }
            guard let tracks = reply?.tracks else { throw Failure(message: reply?.error ?? "Missing Mixer tracks") }
            return tracks
        }
        let inserted = try await edit(.init(operation: .send, trackId: source, send: .init(operation: .add)))
        guard let bus = inserted.last, let send = inserted.first(where: { $0.id == source })?.sends?.last else {
            throw Failure(message: "Missing new Return and send")
        }
        try check(bus.kind == "return" && bus.id == send.returnId
                  && send.enabled && send.tap == .postFader && send.gainDb == -1000,
                  "New Return and its silent post-fader send are one edit")
        try check(playback.changeHistory(redo: false), "Queue Undo for a new Return and send")
        var reply: SoundDeskPlayback.TimingReply?
        try await wait(for: "Mixer Undo", in: playback) {
            reply = await playback.takeHistory()
            return reply != nil
        }
        try check(reply?.project?.tracks.count == project.tracks.count
                  && reply?.project?.tracks.first(where: { $0.id == source })?.sends?.contains(where: { $0.id == send.id }) != true,
                  "One Undo removes the Return and the send")
        reply = nil
        try check(playback.changeHistory(redo: true), "Queue Redo for a new Return and send")
        try await wait(for: "Mixer Redo", in: playback) {
            reply = await playback.takeHistory()
            return reply != nil
        }
        try check(reply?.project?.tracks.last?.id == bus.id, "Redo restores the Return identity")
        let second = try await edit(.init(operation: .add, kind: "return"))
        guard let secondBus = second.last, secondBus.kind == "return" else {
            throw Failure(message: "Missing second Return")
        }
        try check(playback.toggle(), "Play through the Mixer")
        try await wait(for: "Mixer playback", in: playback) { playback.status.playing }
        try check(playback.mix(.init(track: source), TimelineAudioGain, -8), "Queue Mixer fader")
        try check(playback.mix(.init(track: source), TimelineAudioPan, 0.25), "Queue Mixer pan")
        let changed = try await edit(.init(operation: .send, trackId: source, send:
            .init(operation: .update, id: send.id, returnId: secondBus.id, enabled: false, gainDb: -6, tap: .preFader)))
        let track = changed.first { $0.id == source }
        let route = track?.sends?.first { $0.id == send.id }
        try check(track?.gainDb == -8 && track?.pan == 0.25 && playback.status.playing,
                  "Mixer fader and pan share the live track settings")
        try check(route?.returnId == secondBus.id && route?.enabled == false && route?.gainDb == -6 && route?.tap == .preFader,
                  "Change send destination, power, gain, and tap by ID")
        let order = [secondBus.id, bus.id] + originalReturns.map(\.id)
        let reordered = try await edit(.init(operation: .reorderReturns, selection: order))
        try check(reordered.filter { $0.kind == "return" }.map(\.id) == order, "Reorder the Return bank")
        let removed = try await edit(.init(operation: .send, trackId: source, send: .init(operation: .remove, id: send.id)))
        try check(removed.first(where: { $0.id == source })?.sends?.contains(where: { $0.id == send.id }) != true
                  && removed.contains(where: { $0.id == secondBus.id }), "Remove a send while retaining its Return")
        try check(playback.pause(), "Pause Mixer playback")
    }

    private static func checkHistory(_ manifest: URL, project: SoundDeskProject) async throws {
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "history baseline", in: playback) { playback.status.ready }
        let position = UInt64(project.sampleRateHz)
        try check(playback.seek(position), "Seek before the history edit")
        try await wait(for: "history test seek", in: playback) { playback.status.frame == position }
        try check(!playback.status.can_undo, "Seeking does not create an undo entry")
        try check(playback.status.project_modified, "An explicit seek marks the saved position as changed")
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: folder) }
        _ = try await playback.saveAs(parent: folder, name: project.name)
        let group = UUID()
        let selected = [project.tracks[0].id, project.tracks[2].id]
        try check(playback.editTracks(.init(operation: .group, selection: selected, trackId: group)), "Queue group edit")
        try await wait(for: "recorded group edit", in: playback) {
            playback.status.can_undo && playback.status.project_modified
        }
        try check(playback.changeHistory(redo: false), "Queue undo")
        var reply: SoundDeskPlayback.TimingReply?
        try await wait(for: "undone group", in: playback) {
            reply = await playback.takeHistory()
            return reply != nil
        }
        try check(reply?.project?.tracks.map(\.id) == project.tracks.map(\.id), "Undo restores the ungrouped track order")
        try check(reply?.project?.transport.playheadFrame == position, "Undo preserves the playhead")
        try await wait(for: "restored saved project state", in: playback) { !playback.status.project_modified }
        try check(playback.changeHistory(redo: true), "Queue redo")
        try await wait(for: "redone group", in: playback) {
            reply = await playback.takeHistory()
            return reply != nil
        }
        try check(reply?.project?.tracks.filter { $0.groupId == group }.map(\.id) == selected,
                  "Redo restores the same group ID and children")
        try await wait(for: "restored unsaved edit", in: playback) { playback.status.project_modified }
    }

    private static func checkSeparationValidationShutdown() async throws {
        guard timeline_audio_separation_available() else { return }
        let suite = "SoundDesk-separation-shutdown-\(UUID())"
        guard let defaults = UserDefaults(suiteName: suite) else {
            throw Failure(message: "Open isolated separation preferences")
        }
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set("/fixture/cpu.onnx", forKey: SeparationPreferences.Kind.cpu.key)
        defaults.set("/fixture/coreml.onnx", forKey: SeparationPreferences.Kind.coreml.key)
        let (started, signalStart) = AsyncStream<Void>.makeStream()
        let (release, releaseSignal) = AsyncStream<Void>.makeStream()
        var calls: [Bool] = []
        let preferences = SeparationPreferences(defaults: defaults) { _, coreml, _ in
            calls.append(coreml)
            signalStart.yield(())
            for await _ in release { break }
            return .init(stems: "Vocals, Drums, Bass, Other", count: 4, bytes: 1, error: nil)
        }
        let recheck = Task { await preferences.revalidate() }
        var startedIterator = started.makeAsyncIterator()
        _ = await startedIterator.next()
        var terminationCompleted = false
        let (quitting, signalQuit) = AsyncStream<Void>.makeStream()
        let termination = Task {
            signalQuit.yield(())
            await preferences.finishForTermination()
            terminationCompleted = true
        }
        var quitIterator = quitting.makeAsyncIterator()
        _ = await quitIterator.next()
        let finishedBeforeValidation = terminationCompleted
        releaseSignal.finish()
        await termination.value
        await recheck.value
        try check(!finishedBeforeValidation && terminationCompleted && preferences.checking == nil,
                  "Wait for model validation before allowing termination")
        try check(calls == [false] && preferences.details.isEmpty &&
                  defaults.string(forKey: SeparationPreferences.Kind.cpu.key) == "/fixture/cpu.onnx",
                  "Ignore a late success and keep saved models without starting CoreML validation on quit")
    }

    private static func checkStemSeparation(_ manifest: URL, model: String, expectedCount: Int? = nil) async throws -> [String] {
        guard timeline_audio_separation_available() else {
            if expectedCount != nil { return [] }
            throw Failure(message: "Stem separation is unavailable")
        }
        let validation = SeparationModels.Validation()
        let info = try await SeparationModels.validate(model, coreml: false, validation: validation)
        guard let names = info.stems?.components(separatedBy: ", "), [4, 6].contains(names.count),
              info.count == names.count,
              expectedCount == nil || expectedCount == names.count,
              names.contains("Vocals"), (info.bytes ?? 0) > 0 else {
            throw Failure(message: "Validate and report CPU model metadata")
        }
        let temporary = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: temporary, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: temporary) }
        let playback = try playbackFixture(manifest: expectedCount == nil ? manifest : nil, accessURL: nil)
        var before = try await playback.loadDocument()
        if expectedCount == nil {
            let saved = try await playback.saveAs(parent: temporary, name: "Stem separation smoke")
            guard let project = saved.project else { throw Failure(message: "Save the stem fixture") }
            before = project
        } else {
            let source = temporary.appending(path: "source.wav")
            try writeMonoSource(source)
            let request = TimelineClipPlacement(tracks: [], clips: [], command: .init(
                action: .dropAudio, clips: [], primary: nil, track: nil, frame: 0, path: source.path
            ))
            try check(playback.importAudio(source, using: request), "Import a source into an unsaved project")
            var imported: TimelineClipPlacement.Reply?
            try await wait(for: "stem source import", in: playback) {
                imported = playback.takeClipEdit()
                return imported != nil
            }
            try check(imported?.error == nil, "Prepare the unsaved stem source")
            before = try await playback.loadDocument()
        }
        guard let clip = before.tracks.first(where: { $0.kind == nil || $0.kind == "audio" })?.clips.first else {
            throw Failure(message: "Missing audio clip for stem separation")
        }
        let reply = try await playback.document(.init(operation: .separate, clip: clip.id, models: .init(cpu: model)))
        try check(reply.stemNames?.map { $0.lowercased() } == names.map { $0.lowercased() } && reply.warnings == [],
                  "Separation reports the completed stem names without a CPU warning")
        try check(reply.tracksChanged == true && reply.waveformsChanged == true,
                  "Publish the arrangement and waveform updates to the Timeline")
        let added = reply.project?.tracks.filter { track in !before.tracks.contains { $0.id == track.id } } ?? []
        try check(added.count == names.count + 1 && added.filter { $0.kind == "group" }.count == 1
            && added.flatMap(\.clips).count == names.count
            && added.flatMap(\.clips).allSatisfy { $0.startFrame == clip.startFrame && $0.lengthFrames == clip.lengthFrames },
                  "Separation publishes all aligned stems and their group")
        try check(reply.project?.tracks.flatMap(\.clips).first(where: { $0.id == clip.id })?.muted == true,
                  "Separation keeps and disables the original clip")
        try check(playback.changeHistory(redo: false), "Undo stem separation")
        try await wait(for: "stem separation Undo", in: playback) {
            guard let project = await playback.takeHistory()?.project else { return false }
            return project.tracks.count == before.tracks.count
                && project.tracks.flatMap(\.clips).first { $0.id == clip.id }?.muted != true
        }
        try check(playback.changeHistory(redo: true), "Redo stem separation")
        try await wait(for: "stem separation Redo", in: playback) {
            guard let project = await playback.takeHistory()?.project else { return false }
            return project.tracks.count == before.tracks.count + names.count + 1
                && project.tracks.flatMap(\.clips).first { $0.id == clip.id }?.muted == true
        }
        return names
    }

    private static func checkDocumentCommands(_ manifest: URL) async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: folder) }
        let blank = try playbackFixture(manifest: nil, accessURL: nil, demoQuality: .init(sampleRateHz: 44_100))
        let blankProject = try await blank.loadDocument()
        try check(blankProject.tracks.isEmpty && blankProject.sampleRateHz == 44_100, "New uses the default quality")
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        let initial = try await playback.loadDocument()
        var quality = ProjectQuality(project: initial)
        quality.sampleRateHz = 44_100
        quality.bufferSizeFrames = 256
        quality.outputSampleFormat = "i16"
        let changed = try await playback.document(.init(operation: .settings, name: "Project settings check",
                                                         quality: quality, integrated: true))
        try check(changed.processingChanged == true && changed.project?.sampleRateHz == 44_100
            && changed.project?.bufferSizeFrames == 256 && changed.project?.outputSampleFormat == "i16"
            && changed.project?.stretchEngine?.id == "timestretch", "Project Settings commits the full draft")
        try check(changed.project?.tracks.first?.clips.first?.lengthFrames == 529_200,
                  "Changing sample rate preserves clip duration")
        let display = SoundDeskProject.Display(trackHeight: .init(2.5), horizontalZoom: 124, horizontalScrollSeconds: 1.5,
                                              verticalScrollPoints: 60, arrangementExpanded: true, timelineEditorHeightPoints: 360)
        let result = try await playback.saveAs(parent: folder, name: "Saved preview", display: display)
        try check(result.saved == true && result.folder?.hasSuffix("/Saved preview") == true
            && !playback.status.project_modified, "First Save returns the saved project location")
        let savedManifest = folder.appending(path: "Saved preview/project.json")
        let saved = try await SoundDeskProject.load(savedManifest)
        try check(saved.name == "Saved preview" && saved.sampleRateHz == 44_100, "Saved settings reopen from disk")
        try check(saved.display == display, "Save As stores the native Timeline layout")
        var collectionDisplay = display
        collectionDisplay.horizontalZoom = 140
        let collected = try await playback.document(.init(operation: .collect, display: collectionDisplay))
        try check(collected.saved == true && collected.message == nil
            && collected.sourceStatus?.contains("Project sources collected and saved") == true,
                  "Collect commits the portable project without a success alert")
        let portable = try await SoundDeskProject.load(savedManifest)
        try check(portable.display == collectionDisplay && !playback.status.project_modified,
                  "Collect saves the current Timeline layout and marks the project saved")
        let projectFolder = savedManifest.deletingLastPathComponent()
        for asset in portable.assets {
            guard let source = asset.source else { continue }
            try check(source.path.hasPrefix("assets/sources/")
                && FileManager.default.fileExists(atPath: projectFolder.appending(path: source.path).path),
                      "Collect copies source audio into the project")
        }
        let cleanup = try await playback.document(.init(operation: .cleanup))
        try check(cleanup.sourceStatus == "No unused project sources" && cleanup.message == nil,
                  "Clean up retains used audio without a success alert")

        let clips = Array(saved.tracks.flatMap(\.clips).prefix(2))
        let start = clips.map(\.startFrame).min() ?? 0
        let end = clips.map(\.endFrame).max() ?? 0
        var selection = ExportSelection(clips: Set(clips.map(\.id)))
        let source = ExportSelectionSource()
        source.update(ExportSelection())
        let menuChanged = Mutex(false)
        withObservationTracking {
            _ = source.available
        } onChange: {
            menuChanged.withLock { $0 = true }
        }
        source.update(selection)
        try check(source.selection == selection && source.available && !menuChanged.withLock { $0 },
                  "Selecting clips updates the export target without refreshing the File menu")
        source.update(nil)
        try check(source.selection == nil && !source.available && menuChanged.withLock { $0 },
                  "An unavailable export clears the target and refreshes the File menu")
        try check(selection.bounds(in: saved) == .init(startFrame: start, endFrame: end),
                  "Export uses the span of the selected clips")
        try check(ExportSelection().bounds(in: saved) == .init(startFrame: 0, endFrame: saved.lastFrame),
                  "Export defaults to the arrangement when nothing is selected")
        selection.time = 11_025..<33_075
        try check(selection.bounds(in: saved) == .init(startFrame: 11_025, endFrame: 33_075),
                  "Export gives the time selection priority over the selected clips")
        selection.loop = 0..<44_100
        try check(selection.bounds(in: saved) == .init(startFrame: 0, endFrame: 44_100),
                  "Export gives the enabled loop priority over the time selection")
        selection.loop = nil
        var bounds = selection.bounds(in: saved)
        bounds.startFrame += 2_205
        bounds.endFrame -= 4_410
        try check(bounds.limits(start: true, projectEnd: saved.lastFrame).upperBound == bounds.endFrame - 1
            && bounds.limits(start: false, projectEnd: saved.lastFrame).lowerBound == bounds.startFrame + 1,
                  "Export endpoint edits keep a positive range")

        let audio = folder.appending(path: "Export.wav")
        var exportSettings = ExportSettings()
        exportSettings.includeTail = false
        _ = try await playback.document(.init(operation: .export, path: audio.path, overwrite: false,
                                              options: exportSettings.options(bounds: bounds, projectRate: 44_100)))
        let file = try AVAudioFile(forReading: audio)
        try check(file.length == Int64(bounds.endFrame - bounds.startFrame) && file.fileFormat.sampleRate == 44_100,
                  "Export writes the edited interval as a readable WAV")
        let invalid = folder.appending(path: "Empty.wav")
        do {
            let invalidBounds = ExportBounds(startFrame: 100, endFrame: 100)
            _ = try await playback.document(.init(operation: .export, path: invalid.path, overwrite: false,
                                                   options: ExportSettings().options(bounds: invalidBounds, projectRate: 44_100)))
            throw Failure(message: "Export accepted an empty interval")
        } catch let error as AudioPreferences.Error {
            try check(error.message.contains("positive length") && !FileManager.default.fileExists(atPath: invalid.path),
                      "Export rejects an empty interval without publishing a file")
        }
        try check(playback.seek(22_050), "Seek after saving")
        try await wait(for: "edited navigation", in: playback) { playback.status.project_modified }
        var revisedDisplay = display
        revisedDisplay.horizontalZoom = 155
        revisedDisplay.arrangementExpanded = false
        _ = try await playback.document(.init(operation: .save, display: revisedDisplay))
        let updated = try await SoundDeskProject.load(savedManifest)
        try check(updated.transport.playheadFrame == 22_050 && !playback.status.project_modified,
                  "Regular Save records the explicit playhead position")
        try check(updated.display == revisedDisplay, "Regular Save records the updated Timeline layout")

        let audioAssets = portable.assets.filter { $0.source != nil }
        guard audioAssets.count >= 2, let removedPath = audioAssets[1].source?.path else {
            throw Failure(message: "The source maintenance fixture needs two recordings")
        }
        let kept = audioAssets[0].id
        let removed = audioAssets[1].id
        let keptClips = saved.tracks.flatMap(\.clips).filter { $0.assetId == kept }.map(\.id)
        let removedClips = saved.tracks.flatMap(\.clips).filter { $0.assetId == removed }.map(\.id)
        let clipTrack = saved.tracks.first { track in track.clips.contains { $0.assetId == kept } }?.id
        try check(playback.copyClips(.clips(keptClips)) != nil, "Keep one source on the clip clipboard")
        try check(playback.place(.init(tracks: [], clips: [], command: .init(
            action: .delete, clips: keptClips + removedClips, primary: keptClips.first, track: clipTrack, frame: 0
        ))), "Remove the clips that use two collected recordings")
        var deletion: TimelineClipPlacement.Reply?
        try await wait(for: "clip deletion before cleanup", in: playback) {
            deletion = playback.takeClipEdit()
            return deletion != nil
        }
        try check(deletion?.error == nil, deletion?.error ?? "Remove the clips before cleanup")
        let previousManifest = try Data(contentsOf: savedManifest)
        let pruned = try await playback.document(.init(operation: .cleanup))
        try check(pruned.project?.assets.contains { $0.id == kept } == true
            && pruned.project?.assets.contains { $0.id == removed } == false
            && pruned.sourceStatus == "Removed 1 unused source. Save to keep the changes.",
                  "Clean up protects the clipboard source and reports the removal")
        try check(playback.status.project_modified
            && FileManager.default.fileExists(atPath: projectFolder.appending(path: removedPath).path)
            && (try Data(contentsOf: savedManifest)) == previousManifest,
                  "Clean up leaves the media and saved manifest in place")

        let missing = projectFolder.appending(path: removedPath)
        let held = folder.appending(path: "Held source.wav")
        try FileManager.default.moveItem(at: missing, to: held)
        defer { try? FileManager.default.moveItem(at: held, to: missing) }
        do {
            _ = try await playback.document(.init(operation: .collect))
            throw Failure(message: "Collect accepted a missing Undo source")
        } catch let error as AudioPreferences.Error {
            try check(error.message.contains(missing.lastPathComponent)
                && (try Data(contentsOf: savedManifest)) == previousManifest,
                      "Collect reports a missing Undo source and preserves the saved manifest")
        }
    }

    private static func checkTimingEdits(_ manifest: URL, project: SoundDeskProject) async throws {
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "timing edit project", in: playback) { playback.status.ready }
        let rate = UInt64(project.sampleRateHz)
        try check(playback.setLoop(true, range: rate...rate * 2), "Queue the timing fixture loop")
        try check(playback.changeTiming(.tempo(0, 60)), "Queue a tempo edit")
        var reply: SoundDeskPlayback.TimingReply?
        try await wait(for: "tempo edit", in: playback) {
            reply = await playback.takeTimingEdit()
            return reply != nil
        }
        guard let updated = reply?.project else {
            throw Failure(message: reply?.error ?? "Missing tempo edit project")
        }
        try check(updated.clock.timing(at: 0).bpm == 60, "Publish the committed tempo")
        try check(updated.transport.loop?.startFrame == rate * 2 &&
                  updated.transport.loop?.endFrame == rate * 4, "Retime the loop with the shared clock")

        let signature = SoundDeskProject.Signature(numerator: 7, denominator: 8)
        try check(playback.changeTiming(.signature(0, signature)), "Queue a signature edit")
        try await wait(for: "signature edit", in: playback) {
            reply = await playback.takeTimingEdit()
            return reply != nil
        }
        try check(reply?.project?.clock.timing(at: 0).signature == signature &&
                  reply?.project?.clock.timing(at: 0).bpm == 60, "Publish the signature and retain tempo")
    }

    private static func checkArrangementEdits(_ manifest: URL, rate: UInt64) async throws {
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "arrangement baseline", in: playback) { playback.status.ready }
        func commit(_ request: TimelineArrangementEdit) async throws -> SoundDeskProject {
            try check(playback.changeTiming(.arrangement(request)), "Queue \(request.operation) arrangement edit")
            var reply: SoundDeskPlayback.TimingReply?
            try await wait(for: "arrangement edit reply", in: playback) {
                reply = await playback.takeTimingEdit()
                return reply != nil
            }
            guard let project = reply?.project else { throw Failure(message: reply?.error ?? "Missing arrangement project") }
            return project
        }

        let marker = TimelineArrangementEdit.Item(lane: .marker, id: UUID())
        let tempo = TimelineArrangementEdit.Item(lane: .tempo, id: UUID())
        let meter = TimelineArrangementEdit.Item(lane: .signature, id: UUID())
        let added = try await commit(.init(operation: .add, lane: .marker, id: marker.id, frame: 0))
        try check(added.markers?.first?.lengthFrames == rate * 2, "Add a one-bar section")
        let renamed = try await commit(.init(operation: .edit, item: marker, name: "Verse"))
        try check(renamed.markers?.first?.name == "Verse", "Rename the section")
        let moved = try await commit(.init(operation: .move, item: marker, selected: [], delta: Int64(rate), linked: false))
        try check(moved.markers?.first?.startFrame == rate, "Move the section")

        _ = try await commit(.init(operation: .add, lane: .tempo, id: tempo.id, frame: 3 * rate))
        let movedTempo = try await commit(.init(operation: .move, item: tempo, bpm: 108, selected: [],
                                                delta: Int64(rate), linked: false))
        let tempoFrame = UInt64((Double(4 * rate) * 120 / 114).rounded())
        try check(movedTempo.timing?.tempos?.contains { $0.id == tempo.id && $0.startFrame == tempoFrame && $0.bpm == 108 } == true,
                  "Move and change a tempo point")
        let changedTempo = try await commit(.init(operation: .edit, item: tempo, bpm: 112))
        try check(changedTempo.timing?.tempos?.last?.bpm == 112, "Edit exact BPM")
        let copy = TimelineArrangementEdit.Item(lane: .tempo, id: UUID())
        let copied = try await commit(.init(operation: .move, item: tempo, bpm: 96, selected: [],
                                           delta: 0, linked: false, copyId: copy.id))
        try check(copied.timing?.tempos?.suffix(2).map(\.bpm) == [112, 96]
                  && copied.timing?.tempos?.last?.id == copy.id
                  && copied.timing?.tempos?.last?.startFrame == changedTempo.timing?.tempos?.last?.startFrame,
                  "Copy a tempo point at the same position with a new BPM")
        let merged = try await commit(.init(operation: .move, item: copy, bpm: 112, selected: [], delta: 0, linked: false))
        try check(merged.timing?.tempos?.count == 2 && merged.timing?.tempos?.last?.id == tempo.id
                  && merged.timing?.tempos?.last?.bpm == 112, "Merge the copy into the matching Tempo point")

        let signature = SoundDeskProject.Signature(numerator: 7, denominator: 8)
        let revised = SoundDeskProject.Signature(numerator: 3, denominator: 4)
        _ = try await commit(.init(operation: .add, lane: .signature, id: meter.id, frame: 6 * rate, signature: signature))
        let editedMeter = try await commit(.init(operation: .edit, item: meter, signature: revised))
        try check(editedMeter.timing?.signatures?.last?.signature == revised, "Edit a signature")
        let movedMeter = try await commit(.init(operation: .move, item: meter, selected: [], delta: Int64(rate), linked: false))
        try check(movedMeter.timing?.signatures?.last?.startFrame == 7 * rate, "Move the signature change")

        let initialTempo = TimelineArrangementEdit.Item(lane: .tempo, id: movedMeter.timing?.tempos?.first?.id)
        let initialMeter = TimelineArrangementEdit.Item(lane: .signature, id: movedMeter.timing?.signatures?.first?.id)
        let deleted = try await commit(.init(operation: .delete, items: [marker, tempo, meter, initialTempo, initialMeter]))
        try check(deleted.markers?.isEmpty != false && deleted.timing?.tempos?.last?.startFrame ?? 0 == 0
                  && deleted.timing?.signatures?.last?.startFrame ?? 0 == 0, "Delete changes and retain the origin")
        try check(playback.changeHistory(redo: false), "Undo arrangement deletion")
        var undo: SoundDeskPlayback.TimingReply?
        try await wait(for: "restored arrangement changes", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        try check(undo?.project?.markers?.first?.id == marker.id && undo?.project?.timing?.tempos?.last?.id == tempo.id
                  && undo?.project?.timing?.signatures?.last?.id == meter.id, "Restore all arrangement IDs in one Undo")
    }

    private static func checkCatalogs(_ manifest: URL, project: SoundDeskProject) async throws {
        let library = SoundDeskPlayback.catalogs()
        guard let source = project.assets.first,
              let fx = library.effects.first?.entries.first,
              let chord = library.chords.first?.entries.first else {
            throw Failure(message: "Missing catalog items")
        }
        try check(library.chords.count == 12 && library.components.flatMap(\.entries).contains { $0.id == "daw.oscillator" },
                  "Load the shared catalogs")
        let effects = library.effects.flatMap(\.entries)
        let builtIn = effects.filter { !$0.id.hasPrefix("hosted:") }
        try check(!builtIn.isEmpty && builtIn.allSatisfy {
            $0.effectPreview?.unit.typeId == $0.id && $0.effectPreview?.unit.state.isEmpty == false
        }, "Load built-in effect previews with their default controls")
        try check(effects.filter { $0.id.hasPrefix("hosted:") }.allSatisfy {
            $0.effectPreview?.unit.typeId == "daw.external" && $0.effectPreview?.unit.state["plugin"]?.object != nil
        }, "Hosted effect previews retain the plug-in identity")
        try check(library.effects.suffix(2).map(\.name) == ["VST3", "CLAP"]
            && library.components.suffix(2).map(\.name) == ["VST3", "CLAP"]
            && library.midiScales.count == 13, "Expose plug-in formats and all shared MIDI scales")
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "catalog project", in: playback) { playback.status.ready }
        let audio = UUID()
        let midi = UUID()
        let sourceDrop = TimelineClipPlacement(tracks: [], clips: [], catalog: .init(
            kind: .sources, entries: [source.id.uuidString], track: nil, newTrack: audio, frame: 0
        ))
        let chordDrop = TimelineClipPlacement(tracks: [], clips: [], catalog: .init(
            kind: .chords, entries: [chord.id], track: nil, newTrack: midi, frame: 0
        ))
        let invalidChordDrop = TimelineClipPlacement(tracks: [], clips: [], catalog: .init(
            kind: .chords, entries: [chord.id], track: project.tracks[0].id, newTrack: nil, frame: 0
        ))
        try check(playback.preview(invalidChordDrop) == nil, "Reject chords on an audio track")
        try check(!playback.status.can_undo, "Catalog previews leave history unchanged")
        func place(_ request: TimelineClipPlacement) async throws -> TimelineClipPlacement.Reply {
            let preview = playback.preview(request)
            try check(preview?.incoming?.count == 1, "Preview a catalog clip")
            try check(playback.place(request), "Queue catalog clip drop")
            var reply: TimelineClipPlacement.Reply?
            try await wait(for: "catalog placement", in: playback) {
                reply = playback.takeClipEdit()
                return reply != nil
            }
            guard let reply, reply.error == nil else { throw Failure(message: reply?.error ?? "Missing catalog placement") }
            return reply
        }
        let placedSource = try await place(sourceDrop)
        try check(placedSource.destination == audio && placedSource.tracks?.first?.clips.first?.assetId == source.id,
                  "Drop an existing source without copying the asset")
        let placedChord = try await place(chordDrop)
        try check(placedChord.destination == midi && placedChord.assets?.first?.midiPattern?.notes.count == 3,
                  "Drop a chord with the shared note recipe")

        func install(_ request: CatalogUnitEdit) async throws -> SoundDeskProject {
            try check(playback.changeTiming(.catalogUnits(request)), "Queue a catalog unit")
            var reply: SoundDeskPlayback.TimingReply?
            try await wait(for: "catalog unit addition", in: playback) {
                reply = await playback.takeTimingEdit()
                return reply != nil
            }
            guard let project = reply?.project else {
                let subject = request.instrument?.operation.rawValue ?? request.entries.joined(separator: ", ")
                throw Failure(message: "Catalog edit \(subject): \(reply?.error ?? "Missing project")")
            }
            return project
        }
        let effect = try await install(.init(kind: .effects, entries: [fx.id], track: nil))
        try check(effect.master.effects?.count == (project.master.effects?.count ?? 0) + 1, "Add an effect to Master")
        guard let eq = effect.master.effects?.last else { throw Failure(message: "Missing Master effect") }
        func editEffect(_ edit: EffectEdit) async throws -> [SoundDeskProject.Effect] {
            let revision = try await install(.init(kind: .effects, entries: [], track: nil, effect: edit))
            return revision.master.effects ?? []
        }
        let inserted = try await install(.init(kind: .effects, entries: ["daw.bitcrusher", "daw.saturator"], track: nil, before: eq.id))
        try check(inserted.master.effects?.suffix(3).map(\.unit.typeId) == ["daw.bitcrusher", "daw.saturator", fx.id],
                  "Insert a catalog group at the indicated position in catalog order")
        let collapsed = try await install(.init(kind: .effects, entries: [], track: nil, collapseEffects: true))
        try check(collapsed.master.effects?.map(\.id) == inserted.master.effects?.map(\.id)
            && collapsed.master.effects?.suffix(3).allSatisfy { $0.unit.state["collapsed"]?.flag == true } == true,
                  "Collapse all supported effects without changing their order or identity")
        let expanded = try await install(.init(kind: .effects, entries: [], track: nil, collapseEffects: false))
        try check(expanded.master.effects?.suffix(3).allSatisfy { $0.unit.state["collapsed"]?.flag != true } == true,
                  "Expand all effects in the chain")
        for unit in inserted.master.effects?.suffix(3).dropLast() ?? [] {
            _ = try await editEffect(.init(operation: .remove, id: unit.id))
        }
        let curve = await playback.effectResponse(eq.id)
        try check(curve.points.count == 160 && curve.points.allSatisfy(\.isFinite) && curve.bands.count == 3, "Use the shared equalizer response in the lane")
        _ = try await editEffect(.init(operation: .parameter, id: eq.id, band: 0, field: "gain_db", value: .number(6)))
        let updatedCurve = await playback.effectResponse(eq.id)
        try check(updatedCurve.points.first.map { $0 > 5 } == true, "Native band gain changes the rendered response")
        let graphDraft = EffectEdit(operation: .parameter, id: eq.id, band: 0,
                                            parameters: ["frequency_hz": .number(800), "gain_db": .number(-12), "q": .number(1.5)])
        let graphPreview = await playback.effectResponse(eq.id, preview: graphDraft)
        try check(graphPreview.points.first.map { $0 < -11 } == true, "Preview all EQ point parameters in the shared response")
        let savedCurve = await playback.effectResponse(eq.id)
        try check(savedCurve.points == updatedCurve.points, "Preview does not change the saved effect")
        try check(playback.toggle(), "Play through the Master effect")
        let key = eq.id.uuidString.lowercased()
        try await wait(for: "stereo effect peaks", in: playback) {
            guard let meter = await playback.effectPlots([eq.id])?[key]?.output else { return false }
            return meter.count == 2 && meter.allSatisfy { ($0.peak ?? 0) > 0 }
        }
        try await wait(for: "live EQ spectrum", in: playback) {
            await playback.effectPlots([eq.id])?[key]?.spectrum?.count == 512
        }
        let meterOnly = await playback.effectPlots([eq.id], includeBody: false)?[key]
        try check(meterOnly?.output?.count == 2 && meterOnly?.spectrum == nil && meterOnly?.soloBands == nil,
                  "Keep collapsed effect meters without collecting a spectrum or band data")
        let request = CatalogUnitEdit(kind: .effects, entries: [], track: nil, effect: graphDraft)
        let beforePreview = playback.status.frame
        playback.previewEffect(request)
        try await wait(for: "the playhead advances during a temporary graph edit", in: playback) {
            playback.status.playing && playback.status.frame > beforePreview
        }
        playback.previewEffect(nil)
        let cancelledCurve = await playback.effectResponse(eq.id)
        try check(cancelledCurve.points == updatedCurve.points, "Cancel leaves the committed EQ response intact")
        let committed = try await editEffect(graphDraft)
        let committedBand = committed.last?.unit.state["bands"]?.array?.first?.object
        try check(committedBand?["frequency_hz"]?.number == 800 && committedBand?["gain_db"]?.number == -12
                  && committedBand?["q"]?.number == 1.5, "Release commits all point parameters together")
        try check(playback.changeHistory(redo: false), "Undo the graph release")
        var graphUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "graph undo", in: playback) {
            graphUndo = await playback.takeHistory()
            return graphUndo != nil
        }
        let originalBand = graphUndo?.project?.master.effects?.last?.unit.state["bands"]?.array?.first?.object
        try check(originalBand?["gain_db"]?.number == 6 && originalBand?["frequency_hz"]?.number != 800
                  && originalBand?["q"]?.number != 1.5, "One Undo restores the entire graph gesture")
        let filtered = try await install(.init(kind: .effects, entries: ["daw.filter"], track: nil))
        guard let filter = filtered.master.effects?.last else { throw Failure(message: "Missing preview Filter") }
        func filterGain(_ gain: Double) -> EffectEdit {
            .init(operation: .parameter, id: filter.id, parameters: ["level_db": .number(gain)])
        }
        func filterIsAudible() async -> Bool {
            let meter = await playback.effectPlots([filter.id])?[filter.id.uuidString.lowercased()]?.output
            return meter?.contains { $0.value > 0.001 } == true
        }
        try await wait(for: "Filter output before a knob drag", in: playback) { await filterIsAudible() }
        let silentDraft = CatalogUnitEdit(kind: .effects, entries: [], track: nil, effect: filterGain(-1000))
        playback.previewEffect(silentDraft)
        try await wait(for: "muted Filter output during a knob drag", in: playback) {
            let meter = await playback.effectPlots([filter.id])?[filter.id.uuidString.lowercased()]?.output
            return playback.status.playing && meter?.count == 2 && meter?.allSatisfy { $0.value < 0.00001 } == true
        }
        let duringDrag = try await playback.loadDocument()
        try check(duringDrag.master.effects?.last?.unit.state["level_db"]?.number == 0,
                  "Keep the authored knob value during audible preview")
        playback.previewEffect(nil)
        try await wait(for: "restored Filter output after cancelling a knob drag", in: playback) { await filterIsAudible() }

        playback.previewEffect(silentDraft)
        let released = try await editEffect(filterGain(-12))
        try check(released.last?.unit.state["level_db"]?.number == -12, "Release commits the final knob value")
        try await wait(for: "audible released value after a queued silent preview", in: playback) { await filterIsAudible() }
        try check(playback.changeHistory(redo: false), "Undo the knob release")
        var knobUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "knob undo", in: playback) {
            knobUndo = await playback.takeHistory()
            return knobUndo != nil
        }
        try check(knobUndo?.project?.master.effects?.last?.unit.state["level_db"]?.number == 0,
                  "One Undo restores the value before the knob drag")
        _ = try await editEffect(.init(operation: .remove, id: filter.id))
        try check(playback.pause(), "Pause the Master effect")
        try await wait(for: "held stereo effect peaks", in: playback) {
            guard let meter = await playback.effectPlots([eq.id])?[key]?.output else { return false }
            return meter.count == 2 && meter.allSatisfy { $0.value == 0 && ($0.peak ?? 0) > 0 }
        }
        playback.resetEffectOutput(eq.id)
        try await wait(for: "cleared stereo effect peaks", in: playback) {
            guard let meter = await playback.effectPlots([eq.id])?[key]?.output else { return false }
            return meter.count == 2 && meter.allSatisfy { $0.peak == 0 }
        }
        let poweredOff = try await editEffect(.init(operation: .power, id: eq.id, enabled: false))
        try check(poweredOff.last?.unit.state["enabled"]?.flag == false, "Bypass uses the persisted unit state")
        let duplicated = try await editEffect(.init(operation: .duplicate, id: eq.id))
        guard let copy = duplicated.last else { throw Failure(message: "Missing effect copy") }
        try check(copy.id != eq.id && duplicated.count == poweredOff.count + 1, "Duplicate effects with fresh IDs")
        let moved = try await editEffect(.init(operation: .move, id: copy.id, before: eq.id))
        try check(moved.suffix(2).map(\.id) == [copy.id, eq.id], "Reorder the live effect chain")
        let removed = try await editEffect(.init(operation: .remove, id: copy.id))
        try check(removed.map(\.id) == poweredOff.map(\.id), "Remove just the requested effect")
        func editModulation(_ edit: ModulationEdit) async throws -> ParameterModulation {
            _ = try await editEffect(.init(operation: .modulation, id: eq.id, modulation: edit))
            guard let model = await playback.effectModulation(eq.id, on: nil) else {
                throw Failure(message: "Missing effect modulation model")
            }
            return model
        }
        let opened = try await editModulation(.init(operation: .open, enabled: true))
        try check(opened.destinations.count == 7, "Read the shared EQ modulation destinations")
        let added = try await editModulation(.init(operation: .add))
        guard let route = added.routes.last, let target = added.destinations.last?.destination else {
            throw Failure(message: "Missing modulation route or destination")
        }
        _ = try await editModulation(.init(operation: .assign, id: route.id, destination: target))
        _ = try await editModulation(.init(operation: .source, id: route.id, track: audio))
        let adjusted = try await editModulation(.init(operation: .amount, id: route.id, amount: 2))
        try check(adjusted.routes.last?.track == audio && adjusted.routes.last?.amount == 2 &&
                  adjusted.routes.last?.destination == target, "Commit the source, destination and signed amount")
        guard var sidechain = adjusted.routes.last?.sidechain else { throw Failure(message: "Missing sidechain settings") }
        sidechain["tap"] = .choice("post_fader")
        sidechain["detector"] = .choice("rms")
        sidechain["filter"] = .flag(true)
        sidechain["invert"] = .flag(true)
        let edited = try await editModulation(.init(operation: .sidechain, id: route.id, settings: sidechain))
        try check(edited.routes.last?.sidechain == sidechain, "Round-trip the native detector, filter and mapping edits")
        _ = try await editEffect(.init(operation: .power, id: eq.id, enabled: true))
        var mappingDraft = sidechain
        mappingDraft["lower_db"] = .number(-100)
        mappingDraft["upper_db"] = .number(-90)
        let sidechainDraft = CatalogUnitEdit(kind: .effects, entries: [], track: nil,
            effect: .init(operation: .modulation, id: eq.id,
                          modulation: .init(operation: .sidechain, id: route.id, settings: mappingDraft)))
        try await checkSidechainResponse(route.id, source: audio, draft: sidechainDraft,
                                         rate: UInt64(project.sampleRateHz), in: playback)
        try await wait(for: "the modulated EQ knob and response", in: playback) {
            guard let reading = await playback.effectPlots([eq.id])?[eq.id.uuidString.lowercased()],
                  let indicator = reading.modulation?["2:q"], let range = indicator.range,
                  range.count == 2, let live = indicator.live else { return false }
            return abs(range[1] - range[0] - 2) < 0.001 &&
                live > range[0] && live <= range[1] && reading.equalizerResponse?.points.count == 160
        }
        func editSidechainSourceTracks(_ edit: TrackEdit) async throws -> SoundDeskPlayback.TrackMoveReply {
            try check(playback.editTracks(edit), "Queue a sidechain source track edit")
            var reply: SoundDeskPlayback.TrackMoveReply?
            try await wait(for: "sidechain source track edit", in: playback) {
                reply = playback.takeTrackMove()
                return reply != nil
            }
            guard let reply, reply.error == nil else {
                throw Failure(message: reply?.error ?? "Missing sidechain source track reply")
            }
            return reply
        }
        try check(playback.pause(), "Pause while setting up sidechain source tracks")
        try await wait(for: "paused sidechain fixture setup", in: playback) { !playback.status.playing }
        let group = UUID()
        _ = try await editSidechainSourceTracks(.init(operation: .group, selection: [audio], trackId: group))
        let sent = try await editSidechainSourceTracks(.init(operation: .send, trackId: audio, send: .init(operation: .add)))
        let beat = try await editSidechainSourceTracks(.init(operation: .add, kind: "beat"))
        guard let send = sent.tracks?.first(where: { $0.id == audio })?.sends?.last,
              let beatTrack = beat.selection?.first?.track else {
            throw Failure(message: "Missing Return or Beat sidechain source")
        }
        _ = try await editSidechainSourceTracks(.init(operation: .send, trackId: audio, send:
            .init(operation: .update, id: send.id, returnId: send.returnId, gainDb: 0, tap: .preFader)))
        let row = try await editSidechainSourceTracks(.init(operation: .addSubtrack, trackId: beatTrack))
        guard let subtrack = row.selection?.first?.subtrack, let sample = placedSource.incoming?.first else {
            throw Failure(message: "Missing Beat row or sample")
        }
        let loaded = try await playback.document(.init(operation: .beatSample, clip: sample, subtrack: subtrack))
        try check(loaded.project != nil, "Load the Beat sidechain sample")
        func placeBeat(_ request: TimelineClipPlacement) async throws -> TimelineClipPlacement.Reply {
            try check(playback.place(request), "Queue a Beat sidechain pattern edit")
            var reply: TimelineClipPlacement.Reply?
            try await wait(for: "Beat sidechain pattern edit", in: playback) {
                reply = playback.takeClipEdit()
                return reply != nil
            }
            guard let reply, reply.error == nil else {
                throw Failure(message: reply?.error ?? "Missing Beat sidechain pattern reply")
            }
            return reply
        }
        let beatClip = try await placeBeat(.init(tracks: [], clips: [], command:
            .init(action: .addPattern, clips: [], primary: nil, track: beatTrack, frame: 0)))
        guard let pattern = beatClip.incoming?.first else { throw Failure(message: "Missing Beat sidechain clip") }
        _ = try await placeBeat(.init(tracks: [], clips: [], editor:
            .init(operation: .beatStep, clip: pattern, id: subtrack, tick: 0, velocity: 127)))
        try check(playback.seek(0) && playback.toggle(), "Play all sidechain source types")
        var previousSource = audio
        let sourceCases: [(UUID, String, UUID?)] = [
            (midi, "Tracks", nil), (beatTrack, "Tracks", beatTrack),
            (subtrack, "Tracks", beatTrack), (group, "Groups", nil), (send.returnId, "Returns", nil),
        ]
        for (source, groupName, beat) in sourceCases {
            let reassigned = try await editModulation(.init(operation: .source, id: route.id, track: source))
            try check(reassigned.routes.last?.track == source && reassigned.sources.contains {
                $0.track == source && $0.group == groupName && $0.beat == beat && $0.available == true
            }, "Select the source from the native \(groupName) catalog")
            let previous = previousSource
            playback.monitorSidechain(route.id, source: previous, enabled: true)
            playback.monitorSidechain(route.id, source: source, enabled: true)
            defer {
                playback.monitorSidechain(route.id, source: previous, enabled: false)
                playback.monitorSidechain(route.id, source: source, enabled: false)
            }
            try await wait(for: "telemetry from the reassigned \(groupName) sidechain", in: playback) {
                guard playback.sidechainReading(route.id, source: previous) == nil,
                      let reading = playback.sidechainReading(route.id, source: source), reading.input > -90 else {
                    return false
                }
                return abs(reading.value - min(1, max(0, (reading.input + 36) / 30))) < 0.001
            }
            previousSource = source
        }
        _ = try await editModulation(.init(operation: .source, id: route.id, track: audio))
        _ = try await editEffect(.init(operation: .power, id: eq.id, enabled: false))
        let inactive = try await editModulation(.init(operation: .power, id: route.id, enabled: false))
        try check(inactive.routes.last?.enabled == false, "Bypass a modulation route")
        let extraRoute = try await editModulation(.init(operation: .add))
        guard let second = extraRoute.routes.last, second.id != route.id else {
            throw Failure(message: "Missing second modulation route")
        }
        let reorderedRoutes = try await editModulation(.init(operation: .move, id: route.id))
        try check(reorderedRoutes.routes.map(\.id) == [second.id, route.id] &&
                  reorderedRoutes.routes.last?.sidechain != nil && reorderedRoutes.routes.last?.track == audio,
                  "Move a modulation strip with its sidechain settings")
        _ = try await editModulation(.init(operation: .remove, id: second.id))
        let deleted = try await editModulation(.init(operation: .remove, id: route.id))
        try check(deleted.routes.isEmpty, "Remove the requested modulation route")

        let transient = try await install(.init(kind: .effects, entries: ["daw.transient-shaper"], track: nil))
        guard let transientID = transient.master.effects?.last?.id else {
            throw Failure(message: "Missing transient shaper")
        }
        _ = try await editEffect(.init(operation: .parameter, id: transientID, field: "attack_db", value: .number(8)))
        let preview = await playback.effectResponse(transientID)
        try check(preview.points.count == 201 && preview.points.contains { $0 > 3 }, "Use the shared transient envelope preview")

        for (type, samples) in [("daw.compressor", 1), ("daw.expander", 33)] {
            let project = try await install(.init(kind: .effects, entries: [type], track: nil))
            guard let unit = project.master.effects?.last else { throw Failure(message: "Missing curve effect") }
            let parameters: [String: EffectValue] =
                ["threshold_db": .number(-25), "ratio": .number(8), "knee_db": .number(12)]
            let draft = EffectEdit(operation: .parameter, id: unit.id, parameters: parameters)
            let saved = await playback.effectResponse(unit.id)
            let plotted = await playback.effectResponse(unit.id, preview: draft)
            try check(plotted.dynamics?.knee.count == samples && plotted.points != saved.points,
                      "Preview the knee and transfer curve together in \(type)")
            let expanding = type == "daw.expander"
            let authored = unit.unit.state
            let plotDraft = authored.merging(parameters) { _, drag in drag }
            let knobDraft = authored.merging(["curve": .number(0.75)]) { _, drag in drag }
            let immediate = SoundDeskPlayback.dynamicsCurve(plotDraft, expanding: expanding)
            try check(immediate.points == plotted.points && immediate.dynamics == plotted.dynamics,
                      "Sample the \(type) plot draft with the shared dynamics curve")
            if expanding {
                try check(immediate.dynamics.map { $0.minimum < -72 } == true,
                          "The live Expander preview includes the full soft knee")
            }
            try check(SoundDeskPlayback.dynamicsCurve(knobDraft, expanding: expanding).points != saved.points,
                      "Sample a changed \(type) knob before committing")
            let afterPreview = await playback.effectResponse(unit.id)
            try check(afterPreview.points == saved.points && afterPreview.dynamics == saved.dynamics,
                      "Sampling \(type) drafts preserves the saved response")
            _ = try await editEffect(.init(operation: .remove, id: unit.id))
        }

        var multibandIDs: [String: UUID] = [:]
        for type in ["daw.multiband-eq", "daw.multiband-compressor", "daw.exciter"] {
            let project = try await install(.init(kind: .effects, entries: [type], track: nil))
            guard let unit = project.master.effects?.last else { throw Failure(message: "Missing multiband effect") }
            multibandIDs[type] = unit.id
            if type == "daw.multiband-eq" {
                _ = try await editEffect(.init(operation: .addBand, id: unit.id))
                _ = try await editEffect(.init(operation: .addBand, id: unit.id))
            }
            let current = try await editEffect(.init(operation: .power, id: unit.id, enabled: true)).last?.unit.state
            let bands = current?["bands"]?.array?.compactMap(\.object) ?? []
            let ids = bands.compactMap { $0["id"]?.choice }
            guard ids.count >= 2, let first = UUID(uuidString: ids[0]) else {
                throw Failure(message: "Missing reorderable bands for \(type)")
            }
            playback.toggleEffectBandSolo(unit.id, band: first)
            let soloed = await playback.effectPlots([unit.id])
            try check(soloed?[unit.id.uuidString.lowercased()]?.soloBands == [first],
                      "Read the auditioned band by stable ID in \(type)")
            let updated = try await editEffect(.init(operation: .moveBand, id: unit.id, bandId: first)).last?.unit.state
            let moved = updated?["bands"]?.array?.compactMap(\.object) ?? []
            let expected = Array(ids.dropFirst()) + [ids[0]]
            let order = type == "daw.multiband-compressor"
                ? updated?["presentation"]?.array?.compactMap(\.choice) : moved.compactMap { $0["id"]?.choice }
            try check(order == expected, "Reorder band strips in \(type)")
            let reordered = await playback.effectPlots([unit.id])
            try check(reordered?[unit.id.uuidString.lowercased()]?.soloBands == [first],
                      "Preserve band audition after reordering")
            playback.toggleEffectBandSolo(unit.id, band: first)
            let unsoloed = await playback.effectPlots([unit.id])
            try check(unsoloed?[unit.id.uuidString.lowercased()]?.soloBands == [], "Clear band audition")
            if type == "daw.multiband-compressor" {
                try check(moved.compactMap { $0["upper_hz"]?.number } == bands.compactMap { $0["upper_hz"]?.number },
                          "Preserve the ordered crossover frequencies")
            } else if type == "daw.exciter" {
                try check(moved == Array(bands.dropFirst()) + [bands[0]], "Move the Exciter band's settings with its ID")
            }
            if type == "daw.multiband-compressor" {
                guard let updated else { throw Failure(message: "Missing Multiband Compressor settings") }
                let bandCurve = await playback.effectResponse(unit.id, band: first)
                try check(bandCurve.points.count == 161 && bandCurve.points[160] < 12, "Read the selected compressor band's curve")
                let drafts = [
                    EffectEdit(operation: .parameter, id: unit.id, band: 0, bandId: first,
                                       parameters: ["threshold_db": .number(-48), "ratio": .number(8)]),
                    EffectEdit(operation: .parameter, id: unit.id, band: 0, bandId: first,
                                       parameters: ["knee_db": .number(24)])
                ]
                for draft in drafts {
                    let proposed = draft.applyingParameters(to: updated)["bands"]?.array?.compactMap(\.object) ?? []
                    guard let firstBand = proposed.first else { throw Failure(message: "Missing previewed band") }
                    let immediate = SoundDeskPlayback.dynamicsCurve(firstBand, expanding: false)
                    let fromEngine = await playback.effectResponse(unit.id, band: first, preview: draft)
                    try check(immediate.points != bandCurve.points && immediate.points == fromEngine.points &&
                              immediate.dynamics == fromEngine.dynamics, "Sample the band draft with the shared curve")
                    try check(proposed.dropFirst() == moved.dropFirst(), "Preview touches only the band with the matching ID")
                }
                var stale = drafts[0]
                stale.band = moved.count - 1
                try check(stale.applyingParameters(to: updated) == updated,
                          "Reject a stale band index in the preview")
                let afterPreview = await playback.effectResponse(unit.id, band: first)
                try check(afterPreview.points == bandCurve.points && afterPreview.dynamics == bandCurve.dynamics,
                          "Band previews leave the saved curve intact")
            } else if type == "daw.multiband-eq" {
                guard let updated else { throw Failure(message: "Missing Multiband EQ settings") }
                let saved = await playback.effectResponse(unit.id)
                let drafts = [
                    EffectEdit(operation: .parameter, id: unit.id, band: moved.count - 1, bandId: first,
                                       parameters: ["gain_db": .number(9), "frequency_hz": .number(1200)]),
                    EffectEdit(operation: .parameter, id: unit.id, parameters: ["output_gain_db": .number(6)])
                ]
                for draft in drafts {
                    let settings = draft.applyingParameters(to: updated)
                    let immediate = SoundDeskPlayback.multibandEQResponse(settings, sampleRate: project.sampleRateHz)
                    let fromEngine = await playback.effectResponse(unit.id, preview: draft)
                    try check(immediate.points.count == 160 && immediate.points != saved.points &&
                              immediate.points == fromEngine.points && immediate.bands == fromEngine.bands,
                              "Sample the Multiband EQ knob or plot draft with the shared response")
                }
                let afterPreview = await playback.effectResponse(unit.id)
                try check(afterPreview.points == saved.points && afterPreview.bands == saved.bands,
                          "Multiband EQ previews leave the saved response intact")
            }
        }
        let component = try await install(.init(kind: .components, entries: ["daw.oscillator"], track: midi))
        try check(component.tracks.first { $0.id == midi }?.instrument?.layers?.first?.oscillators?.count == 2,
                  "Add an oscillator using the shared component registration")
        try check(playback.changeHistory(redo: false), "Undo the component addition")
        var undo: SoundDeskPlayback.TimingReply?
        try await wait(for: "catalog undo", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        try check(undo?.project?.tracks.first { $0.id == midi }?.instrument?.layers?.first?.oscillators?.count == 1,
                  "Undo the addition without removing earlier catalog edits")
        func editInstrument(_ edit: InstrumentEdit) async throws -> SoundDeskProject.Instrument {
            let updated = try await install(.init(kind: .components, entries: [], track: midi, instrument: edit))
            guard let instrument = updated.tracks.first(where: { $0.id == midi })?.instrument else {
                throw Failure(message: "Missing native instrument")
            }
            return instrument
        }
        let addedLayer = try await editInstrument(.init(operation: .addLayer))
        guard let originalLayer = addedLayer.layers?.first, let newLayer = addedLayer.layers?.last,
              let output = addedLayer.output?.id, let lfos = addedLayer.lfoLane?.id else {
            throw Failure(message: "Missing instrument layers or buses")
        }
        try check(addedLayer.layers?.count == 2 && originalLayer.id != newLayer.id, "Add a parallel instrument layer")
        let mixed = try await editInstrument(.init(operation: .parameter, owner: newLayer.id, path: ["gain_db"], value: .number(-6)))
        try check(mixed.layers?.last?.state["gain_db"]?.number == -6, "Apply a native layer knob to its own bus")
        let withSource = try await install(.init(kind: .components, entries: ["daw.noise"], track: midi, owner: newLayer.id))
        try check(withSource.tracks.first { $0.id == midi }?.instrument?.layers?.last?.state["noise"]?.object != nil,
                  "Add a native component to the selected layer")
        let withProviders = try await install(.init(kind: .components, entries: ["daw.lfo", "daw.envelope"], track: midi, owner: lfos))
        try check(withProviders.tracks.first { $0.id == midi }?.instrument?.lfoLane?.state["lfos"]?.array?.count == 1,
                  "Install an LFO on the shared modulation bus")
        let withMacro = try await install(.init(kind: .components, entries: ["daw.macro"], track: midi, owner: output))
        try check(withMacro.tracks.first { $0.id == midi }?.instrument?.output?.state["macro_module"]?.object?["present"]?.flag == true,
                  "Install a Macro on Output")
        let oscillator = InstrumentEdit.Component(kind: "oscillators")
        let macro = InstrumentEdit.Component(kind: "macros")
        guard let envelopeLane = addedLayer.envelopeLane?.id,
              let firstOscillator = originalLayer.oscillators?.first?.id else {
            throw Failure(message: "Missing oscillator or envelope lane")
        }
        _ = try await install(.init(kind: .components, entries: ["daw.oscillator"], track: midi, owner: originalLayer.id))
        let modulation = await playback.instrumentModulation(oscillator, owner: originalLayer.id, track: midi)
        try check(modulation?.destinations.contains { $0.destination.target == firstOscillator
                      && $0.destination.parameter == "pitch" } == true,
                  "Expose oscillator Pitch by stable source ID")
        try check(modulation?.sources.first { $0.track == midi }?.available == false &&
                  modulation?.sources.first { $0.track == audio }?.available == true,
                  "Show the valid sidechain track and disable the feedback source")
        try check(modulation?.sources.contains { $0.source?.layer == output &&
            $0.label == "Macro 1" && $0.group == "Macros" && $0.groupId == nil } == true,
                  "List an Output Macro under Macros without changing its provider ID")
        _ = try await editInstrument(.init(operation: .modulation, owner: originalLayer.id, component: oscillator,
                                           modulation: .init(operation: .add)))
        guard let route = await playback.instrumentModulation(oscillator, owner: originalLayer.id, track: midi)?.routes.first else {
            throw Failure(message: "Missing oscillator modulation route")
        }
        let reorderedOscillators = try await editInstrument(.init(operation: .moveStrip, owner: originalLayer.id, strip: .oscillator,
                                                   id: firstOscillator, index: 1))
        try check(reorderedOscillators.layers?.first?.oscillators?.last?.id == firstOscillator,
                  "Move the same oscillator to the second strip")
        let movedRoutes = await playback.instrumentModulation(oscillator, owner: originalLayer.id, track: midi)
        try check(movedRoutes?.routes.first?.id == route.id && movedRoutes?.routes.first?.target == firstOscillator,
                  "Keep the oscillator modulation target when its strip moves")
        _ = try await editInstrument(.init(operation: .modulation, owner: originalLayer.id, component: oscillator,
                                           modulation: .init(operation: .source, id: route.id, track: audio)))
        _ = try await editInstrument(.init(operation: .modulation, owner: originalLayer.id, component: oscillator,
                                           modulation: .init(operation: .amount, id: route.id, amount: 12)))
        let oscillatorKey = "\(originalLayer.id.uuidString)/oscillators/\(firstOscillator.uuidString)/transpose".lowercased()
        playback.monitorInstrument(midi)
        try await wait(for: "live modulation readings on the moved oscillator", in: playback) {
            guard let indicator = playback.instrumentDisplay(midi).controls[oscillatorKey],
                  let range = indicator.range, range.count == 2,
                  let low = indicator.live, let high = indicator.high else { return false }
            return abs(range[1] - range[0] - 12) < 0.001 && low <= high &&
                low >= range[0] - 0.001 && high > range[0] + 0.001 && high <= range[1] + 0.001
        }
        try check(playback.instrumentDisplay(audio).controls.isEmpty, "Never reuse an instrument snapshot for another track")
        playback.monitorInstrument(nil)
        _ = try await editInstrument(.init(operation: .modulation, owner: originalLayer.id, component: oscillator,
                                           modulation: .init(operation: .source, id: route.id)))
        let modules = try await install(.init(kind: .components, entries: ["daw.macro"], track: midi, owner: output))
        let controls = modules.tracks.first { $0.id == midi }?.instrument?.output?.state["macro_module"]?.object?["controls"]?.array
        guard let firstMacro = controls?.first?.object?["id"]?.choice.flatMap(UUID.init(uuidString:)) else {
            throw Failure(message: "Missing native Macro strip")
        }
        let powered = try await editInstrument(.init(operation: .parameter, owner: output,
                                                     path: ["macro_module", "controls", firstMacro.uuidString, "enabled"],
                                                     value: .flag(false)))
        try check(powered.output?.state["macro_module"]?.object?["controls"]?.array?.first?.object?["enabled"]?.flag == false,
                  "Toggle the Macro strip without bypassing the module")
        let renamed = try await editInstrument(.init(operation: .parameter, owner: output,
                                                     path: ["macro_module", "controls", firstMacro.uuidString, "name"],
                                                     value: .choice("Filter movement")))
        let namedMacro = renamed.output?.state["macro_module"]?.object?["controls"]?.array?.first?.object
        try check(namedMacro?["id"]?.choice.flatMap(UUID.init(uuidString:)) == firstMacro
                  && namedMacro?["name"]?.choice == "Filter movement",
                  "Rename the Macro without replacing its identity")
        _ = try await editInstrument(.init(operation: .moveStrip, owner: output, strip: .macro, id: firstMacro, index: 1))
        let macroState = await playback.instrumentModulation(macro, owner: output, track: midi)
        try check(macroState?.destinations.last?.destination.target == firstMacro,
                  "Preserve the Macro destination when its strip moves")
        _ = try await install(.init(kind: .components, entries: ["daw.envelope"], track: midi, owner: envelopeLane))
        _ = try await install(.init(kind: .components, entries: ["daw.amplitude-envelope"], track: midi, owner: newLayer.id))
        let shaped = try await editInstrument(.init(operation: .parameters, owner: newLayer.id, path: ["amplitude", "contour"],
                                                    values: [.init(path: ["decay", "time_ms"], value: .number(250)),
                                                             .init(path: ["sustain"], value: .number(0.5))]))
        let contour = shaped.layers?.first { $0.id == newLayer.id }?.state["amplitude"]?.object?["contour"]?.object
        try check(contour?["decay"]?.object?["time_ms"]?.number == 250 && contour?["sustain"]?.number == 0.5,
                  "Commit both envelope plot values atomically")
        try check(playback.changeHistory(redo: false), "Undo the envelope plot gesture")
        undo = nil
        try await wait(for: "envelope plot undo", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        let restored = undo?.project?.tracks.first { $0.id == midi }?.instrument?.layers?.first { $0.id == newLayer.id }?.state["amplitude"]?.object?["contour"]?.object
        try check(restored?["decay"]?.object?["time_ms"]?.number == 100 &&
                  abs((restored?["sustain"]?.number ?? 0) - 0.8) < 0.001, "Undo both envelope changes in one step")
        let withEffect = try await install(.init(kind: .effects, entries: ["daw.compressor"], track: midi, owner: newLayer.id))
        guard let layerEffect = withEffect.tracks.first(where: { $0.id == midi })?.instrument?.layers?.last?.effects?.last else {
            throw Failure(message: "Missing layer effect")
        }
        try check(withEffect.tracks.first { $0.id == midi }?.effects?.isEmpty != false, "Keep layer effects separate from track effects")
        let layerCurve = await playback.effectResponse(layerEffect.id)
        try check(layerCurve.points.count == 161, "Read an instrument layer's effect curve")
        let layerModulation = await playback.effectModulation(layerEffect.id, on: midi)
        try check(layerModulation?.destinations.isEmpty == false, "Read an instrument layer's effect modulation")
        try check(layerModulation?.sources.filter { $0.source?.layer == output && $0.group == "Macros" }.count == 2,
                  "Group the effect's Macro providers under Macros")
        let movedLayer = try await editInstrument(.init(operation: .placeLayers, layers: [newLayer.id],
                                                        before: originalLayer.id, duplicate: false))
        try check(movedLayer.layers?.map(\.id) == [newLayer.id, originalLayer.id], "Move a complete native layer")
        let copiedLayer = try await editInstrument(.init(operation: .placeLayers, layers: [newLayer.id], duplicate: true))
        try check(copiedLayer.layers?.count == 3 && copiedLayer.layers?.last?.effects?.last?.id != layerEffect.id,
                  "Duplicate a native layer with fresh effect identities")
        guard let copy = copiedLayer.layers?.last else { throw Failure(message: "Missing copied layer") }
        let movedGroup = try await editInstrument(.init(operation: .placeLayers, layers: [newLayer.id, copy.id], duplicate: false))
        try check(movedGroup.layers?.map(\.id) == [originalLayer.id, newLayer.id, copy.id] &&
                  movedGroup.layers?[1].effects?.last?.id == layerEffect.id,
                  "Move selected layers together in display order with their effects")
        try check(playback.changeHistory(redo: false), "Undo the layer reorder")
        undo = nil
        try await wait(for: "layer group undo", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        try check(undo?.project?.tracks.first { $0.id == midi }?.instrument?.layers?.map(\.id) ==
                  [newLayer.id, originalLayer.id, copy.id], "Restore the previous layer order in one Undo")
        let removedLayer = try await editInstrument(.init(operation: .removeLayers, layers: [newLayer.id]))
        try check(removedLayer.layers?.count == 2 && removedLayer.layers?.first?.id == originalLayer.id,
                  "Delete the requested layer without changing its sibling")

        guard let equalizer = multibandIDs["daw.multiband-eq"], let compressor = multibandIDs["daw.multiband-compressor"] else {
            throw Failure(message: "Missing the two Master spectrum effects")
        }
        try await checkLiveSpectra(equalizer, compressor, rate: UInt64(project.sampleRateHz), in: playback)

        let sourceProject = try await install(.init(kind: .effects, entries: ["daw.filter", "daw.drive-v2", "daw.saturator"], track: audio))
        guard let sourceEffects = sourceProject.tracks.first(where: { $0.id == audio })?.effects, sourceEffects.count == 3,
              let layer = sourceProject.tracks.first(where: { $0.id == midi })?.instrument?.layers?.first else {
            throw Failure(message: "Missing effect transfer fixture")
        }
        try check(sourceEffects[1].unit.typeId == "daw.drive-v2" &&
                  sourceEffects[1].unit.state["clip"]?.choice == "soft",
                  "Install the shared three-strip Drive")
        let selected = [sourceEffects[0], sourceEffects[2]]
        let selectedIDs = selected.map(\.id)
        let remainingID = sourceEffects[1].id
        let seeded = try await install(.init(kind: .effects, entries: ["daw.bitcrusher"], track: midi, owner: layer.id))
        guard let neighbor = seeded.tracks.first(where: { $0.id == midi })?.instrument?.layers?.first?.effects?.first else {
            throw Failure(message: "Missing destination effect")
        }
        let insert = CatalogUnitEdit(kind: .effects, entries: [], track: midi, owner: layer.id, before: neighbor.id,
                                             transfer: .init(track: audio, owner: nil, ids: Array(selectedIDs.reversed()), duplicate: false))
        var invalidTransfer = insert
        invalidTransfer.before = UUID()
        try check(!playback.canTransferEffect(invalidTransfer), "Reject a stale insertion slot")
        var invalidGroup = insert
        invalidGroup.transfer = .init(track: audio, owner: nil, ids: [selectedIDs[0], UUID()], duplicate: false)
        try check(!playback.canTransferEffect(invalidGroup), "Reject the whole group when one effect is unavailable")
        try check(playback.changeTiming(.catalogUnits(invalidGroup)), "Submit an invalid group to check atomic rejection")
        var invalidReply: SoundDeskPlayback.TimingReply?
        try await wait(for: "invalid group transfer", in: playback) {
            invalidReply = await playback.takeTimingEdit()
            return invalidReply != nil
        }
        try check(invalidReply?.error != nil && invalidReply?.project == nil, "Reject the entire edit at release")
        try check(playback.canTransferEffect(insert), "Preview a group move from an audio track to a MIDI layer")
        let beforeDrop = try await playback.loadDocument()
        try check(beforeDrop.tracks.first(where: { $0.id == audio })?.effects?.map(\.id) == sourceEffects.map(\.id),
                  "Invalid transfer and hover leave the source chain untouched")
        let layerDrop = try await install(insert)
        func layerEffects(_ project: SoundDeskProject) -> [SoundDeskProject.Effect] {
            project.tracks.first(where: { $0.id == midi })?.instrument?.layers?.first?.effects ?? []
        }
        try check(layerEffects(layerDrop).map(\.id) == selectedIDs + [neighbor.id]
                  && layerDrop.tracks.first(where: { $0.id == audio })?.effects?.map(\.id) == [remainingID],
                  "Move the selected effects in chain order and leave the unselected effect in place")
        let localMove = try await install(.init(kind: .effects, entries: [], track: midi, owner: layer.id,
                                               transfer: .init(track: midi, owner: layer.id, ids: selectedIDs, duplicate: false)))
        let reorderedIDs = [neighbor.id] + selectedIDs
        try check(layerEffects(localMove).map(\.id) == reorderedIDs, "Reorder the group in a single layer")
        let copyToTrack = CatalogUnitEdit(kind: .effects, entries: [], track: midi,
                                                 transfer: .init(track: midi, owner: layer.id, ids: selectedIDs, duplicate: true))
        try check(playback.canTransferEffect(copyToTrack), "Preview copying from the layer to the track")
        let copiedToTrack = try await install(copyToTrack)
        let copied = copiedToTrack.tracks.first(where: { $0.id == midi })?.effects ?? []
        try check(copied.map(\.unit.state) == selected.map(\.unit.state)
                  && Set(copied.map(\.id)).isDisjoint(with: selectedIDs)
                  && layerEffects(copiedToTrack).map(\.id) == reorderedIDs,
                  "Copy every effect in chain order with its settings and a fresh identity")
        let moveToTrack = CatalogUnitEdit(kind: .effects, entries: [], track: audio,
                                                 transfer: .init(track: midi, owner: layer.id, ids: selectedIDs, duplicate: false))
        try check(playback.canTransferEffect(moveToTrack), "Preview a drop onto another track's chain")
        let trackDrop = try await install(moveToTrack)
        try check(layerEffects(trackDrop).map(\.id) == [neighbor.id]
                  && trackDrop.tracks.first(where: { $0.id == audio })?.effects?.map(\.id) == [remainingID] + selectedIDs,
                  "Append the whole group at the end of the destination track")
        try check(playback.changeHistory(redo: false), "Undo the cross-chain move")
        var transferUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "effect transfer undo", in: playback) {
            transferUndo = await playback.takeHistory()
            return transferUndo != nil
        }
        guard let restoredTransfer = transferUndo?.project else { throw Failure(message: "Missing transfer undo project") }
        try check(layerEffects(restoredTransfer).map(\.id) == reorderedIDs
                  && restoredTransfer.tracks.first(where: { $0.id == audio })?.effects?.map(\.id) == [remainingID],
                  "One Undo restores both effect chains")
        let copyToLayer = CatalogUnitEdit(kind: .effects, entries: [], track: midi, owner: copy.id,
                                                 transfer: .init(track: midi, owner: layer.id, ids: selectedIDs, duplicate: true))
        try check(playback.canTransferEffect(copyToLayer), "Preview a drop onto a different layer tab")
        let layerCopy = try await install(copyToLayer)
        let layerCopies = layerCopy.tracks.first(where: { $0.id == midi })?.instrument?.layers?.last?.effects?.suffix(2) ?? []
        try check(layerCopies.map(\.unit.typeId) == selected.map(\.unit.typeId)
                  && Set(layerCopies.map(\.id)).isDisjoint(with: selectedIDs)
                  && layerEffects(layerCopy).map(\.id) == reorderedIDs,
                  "Copy the group to another layer without changing the source chain")
        let afterRemoval = try await install(.init(kind: .effects, entries: [], track: midi, owner: layer.id, removeEffects: selectedIDs))
        try check(layerEffects(afterRemoval).map(\.id) == [neighbor.id], "Remove the selection and retain the other layer effects")
        try check(playback.status.playing, "Live effect transfers preserve playback")
    }

    private static func checkSidechainResponse(_ route: UUID, source: UUID, draft: CatalogUnitEdit, rate: UInt64, in playback: SoundDeskPlayback) async throws {
        let curve = SoundDeskPlayback.sidechainCurve(lower: -36, upper: -6, amplitude: false, invert: true)
        let amplitude = SoundDeskPlayback.sidechainCurve(lower: -36, upper: -6, amplitude: true, invert: true)
        try check(curve.count == 161 && amplitude.count == 161 && abs(curve[80] - 0.5) < 0.001 &&
                  amplitude[80] > curve[80] && abs(curve[0] - 1) < 0.001 && abs(curve[160]) < 0.001,
                  "Draw both inverted response curves with the shared sidechain mapping")

        try check(playback.sidechainReading(route, source: source) == nil, "Skip sidechain readings while its graph is hidden")
        playback.monitorSidechain(route, source: source, enabled: true)
        defer { playback.monitorSidechain(route, source: source, enabled: false) }
        try check(playback.setLoop(true, range: 0...rate) && playback.seek(0), "Loop the sidechain source")
        if !playback.status.playing { try check(playback.toggle(), "Play through the sidechain") }
        func readsSavedMapping() -> Bool {
            guard let reading = playback.sidechainReading(route, source: source), (0..<1).contains(reading.value), reading.value > 0 else {
                return false
            }
            let expected = 1 - (reading.input + 36) / 30
            return abs(reading.value - expected) < 0.001 &&
                reading.peakInput >= reading.input && (reading.value...1).contains(reading.peakValue)
        }
        try await wait(for: "live sidechain input and mapped value", in: playback) { readsSavedMapping() }
        playback.previewEffect(draft)
        try await wait(for: "live sidechain mapping draft", in: playback) {
            playback.sidechainReading(route, source: source).map {
                $0.input > -90 && $0.value == 0
            } == true
        }
        playback.previewEffect(nil)
        try await wait(for: "restored sidechain mapping on cancellation", in: playback) { readsSavedMapping() }
        try check(playback.pause(), "Pause the sidechain plot")
        try await wait(for: "cleared sidechain readings", in: playback) {
            !playback.status.playing && playback.sidechainReading(route, source: source) == nil
        }
        try check(playback.toggle(), "Resume catalog playback")
    }

    private static func checkLiveSpectra(_ equalizer: UUID, _ compressor: UUID, rate: UInt64,
                                         in playback: SoundDeskPlayback) async throws {
        try check(playback.pause(), "Pause before seeking for the spectrum check")
        try await wait(for: "paused spectrum fixture", in: playback) { !playback.status.playing }
        try check(playback.setLoop(true, range: 0...rate) && playback.seek(0), "Loop the demo for live spectra")
        try await wait(for: "spectrum fixture seek", in: playback) { playback.status.frame == 0 }
        try check(playback.toggle(), "Play both spectrum effects")
        let ids = [equalizer, compressor]
        let eqKey = equalizer.uuidString.lowercased()
        let compKey = compressor.uuidString.lowercased()
        var previousEq: [Double] = []
        var previousComp: [Double] = []
        try await wait(for: "both spectra in the same Effects Lane", in: playback) {
            let readings = await playback.effectPlots(ids)
            previousEq = readings?[eqKey]?.spectrum ?? []
            previousComp = readings?[compKey]?.spectrum ?? []
            return previousEq.count == 512 && previousComp.count == 512
        }

        let clock = ContinuousClock()
        let deadline = clock.now + .seconds(3)
        var eqLastChanged = clock.now
        var compLastChanged = clock.now
        repeat {
            let shared = await playback.effectPlots(ids)
            try check(shared?[eqKey]?.spectrum?.count == 512 && shared?[compKey]?.spectrum?.count == 512,
                      "Both effects keep publishing spectra in the same lane")

            async let eqReadings = playback.effectPlots([equalizer])
            async let compReadings = playback.effectPlots([compressor])
            let (eq, comp) = await (eqReadings, compReadings)
            guard let eqReading = eq?[eqKey], let compReading = comp?[compKey] else {
                throw Failure(message: "Concurrent Effects Lane requests must both receive their replies")
            }
            guard let eqSpectrum = eqReading.spectrum, let compSpectrum = compReading.spectrum else {
                throw Failure(message: "Both replies must contain a spectrum once playback is ready")
            }
            let now = clock.now
            if eqSpectrum != previousEq { eqLastChanged = now }
            if compSpectrum != previousComp { compLastChanged = now }
            try check(now - eqLastChanged < .seconds(1) && now - compLastChanged < .seconds(1) && playback.status.playing,
                      "Both spectra keep changing during playback")
            previousEq = eqSpectrum
            previousComp = compSpectrum
            try await Task.sleep(for: .milliseconds(30))
        } while clock.now < deadline
    }

    private static func checkLiveNotePitch() async throws {
        let playback = try playbackFixture(manifest: nil, accessURL: nil)
        let project = try await playback.loadDocument()
        guard let projectID = project.projectId else { throw Failure(message: "Missing pitch test project ID") }
        try check(playback.editTracks(.init(operation: .add, kind: "midi")), "Create a MIDI track for retuning")
        var track: UUID?
        try await wait(for: "retuning track", in: playback) {
            track = playback.takeTrackMove()?.selection?.first?.track
            return track != nil
        }
        guard let track else { throw Failure(message: "Missing MIDI track") }
        try check(playback.changeTiming(.catalogUnits(.init(kind: .effects, entries: ["daw.multiband-eq"], track: track))),
                  "Add a spectrum meter after the retuned instrument")
        var timing: SoundDeskPlayback.TimingReply?
        try await wait(for: "spectrum meter for retuning", in: playback) {
            timing = await playback.takeTimingEdit()
            return timing != nil
        }
        guard let effect = timing?.project?.tracks.first(where: { $0.id == track })?.effects?.first?.id else {
            throw Failure(message: timing?.error ?? "Missing spectrum effect")
        }
        func place(_ request: TimelineClipPlacement) async throws -> TimelineClipPlacement.Reply {
            try check(playback.place(request), "Queue a retuning test edit")
            var reply: TimelineClipPlacement.Reply?
            try await wait(for: "retuning edit", in: playback) {
                reply = playback.takeClipEdit()
                return reply != nil
            }
            guard let reply, reply.error == nil else { throw Failure(message: reply?.error ?? "Missing retuning edit result") }
            return reply
        }
        let created = try await place(.init(tracks: [], clips: [], command: .init(
            action: .addPattern, clips: [], primary: nil, track: track, frame: 0
        )))
        guard let clip = created.tracks?.first(where: { $0.id == track })?.clips.first,
              let source = created.assets?.first(where: { $0.id == clip.assetId })?.midiPattern else {
            throw Failure(message: "Missing retuning pattern")
        }
        let id = UUID()
        let duration = source.lengthTicks ?? 960
        func notes(_ pitch: UInt8) -> [TimelineClipPlacement.MIDIChanges] {
            [.init(clip: clip.id, notes: [.init(id: id, startTick: 0, lengthTicks: duration, pitch: pitch, velocity: 100)])]
        }
        _ = try await place(.init(tracks: [], clips: [], midiEdits: notes(69)))
        try check(playback.setMasterGain(-1000) && playback.setLoop(true, range: 0...clip.lengthFrames)
            && playback.toggle(), "Play the repeating test note with Master silenced")
        func hear(_ frequency: Double, stage: String) async throws {
            var observed: Double?
            do {
                try await wait(for: "\(stage) near \(frequency) Hz", in: playback) {
                    guard playback.status.playing,
                          let spectrum = await playback.effectPlots([effect])?[effect.uuidString.lowercased()]?.spectrum,
                          spectrum.count > 1, let peak = spectrum.indices.max(by: { spectrum[$0] < spectrum[$1] }),
                          spectrum[peak] > -60 else { return false }
                    let center = 20 * pow(1000, Double(peak) / Double(spectrum.count - 1))
                    observed = center
                    return abs(log2(center / frequency)) < 0.16
                }
            } catch {
                throw Failure(message: "\(error.localizedDescription). Spectrum peak: \(observed?.description ?? "none"). Track level: \(playback.meter(for: track).heldLeft).")
            }
        }
        try await hear(440, stage: "original note")
        let draft = MIDIPitchPreview(gesture: UUID(), project: projectID, track: track,
                                            notes: [.init(clip: clip.id, note: id, pitch: 81)])
        playback.previewNotePitch(draft)
        try await hear(880, stage: "active drag")
        let previewProject = try await playback.loadDocument()
        let previewClip = previewProject.tracks.first { $0.id == track }?.clips.first
        try check(previewProject.assets.first { $0.id == previewClip?.assetId }?.midiPattern?.notes.first?.pitch == 69,
                  "Audible pitch preview leaves the project unchanged")
        playback.previewNotePitch(nil)
        try await hear(440, stage: "cancelled drag")
        playback.previewNotePitch(draft)
        try await hear(880, stage: "second drag")
        let moved = try await place(.init(tracks: [], clips: [], midiEdits: notes(81), midiPitchGesture: draft.gesture))
        try check(moved.assets?.first?.midiPattern?.notes.first?.pitch == 81, "Release commits the audible pitch")
        try await hear(880, stage: "committed note")
        try check(playback.changeHistory(redo: false), "Undo the committed MIDI pitch")
        var undone: SoundDeskProject?
        try await wait(for: "pitch undo", in: playback) {
            undone = await playback.takeHistory()?.project
            return undone != nil
        }
        let restoredClip = undone?.tracks.first { $0.id == track }?.clips.first
        try check(undone?.assets.first { $0.id == restoredClip?.assetId }?.midiPattern?.notes.first?.pitch == 69,
                  "Undo restores the saved pitch")
        try await hear(440, stage: "undone note")
        try check(playback.pause(), "Pause the retuning fixture")
    }

    private static func checkClipCommands(_ manifest: URL, project: SoundDeskProject) async throws {
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "clip commands project", in: playback) { playback.status.ready }
        let track = project.tracks[0]
        let original = track.clips[0]
        func request(_ action: TimelineClipCommand, _ clips: [UUID], frame: UInt64 = 0)
            -> TimelineClipCommandRequest {
            .init(action: action, clips: clips, primary: clips.first, track: track.id, frame: frame)
        }
        func execute(_ command: TimelineClipCommandRequest) async throws -> TimelineClipPlacement.Reply {
            try check(playback.canPerform(command), "Enable \(command.action) for the selected clips")
            try check(playback.place(.init(tracks: [], clips: [], command: command)), "Queue clip command")
            var reply: TimelineClipPlacement.Reply?
            try await wait(for: "clip command", in: playback) {
                reply = playback.takeClipEdit()
                return reply != nil
            }
            guard let reply, reply.error == nil else { throw Failure(message: reply?.error ?? "Missing clip command result") }
            return reply
        }
        func editPlacement(_ request: TimelineClipPlacement) async throws -> TimelineClipPlacement.Reply {
            try check(playback.place(request), "Queue lower editor edit")
            var reply: TimelineClipPlacement.Reply?
            try await wait(for: "lower editor edit", in: playback) {
                reply = playback.takeClipEdit()
                return reply != nil
            }
            guard let reply, reply.error == nil else { throw Failure(message: reply?.error ?? "Missing editor result") }
            return reply
        }
        func edit(_ command: TimelineClipPlacement.EditorEdit) async throws -> TimelineClipPlacement.Reply {
            try await editPlacement(.init(tracks: [], clips: [], editor: command))
        }
        func editMIDI(_ changes: [TimelineClipPlacement.MIDIChanges]) async throws -> TimelineClipPlacement.Reply {
            try await editPlacement(.init(tracks: [], clips: [], midiEdits: changes))
        }
        try check(!playback.canPerform(request(.split, [original.id])), "Split is disabled at a clip boundary")
        let split = try await execute(request(.split, [original.id], frame: UInt64(project.sampleRateHz)))
        try check(split.incoming?.count == 2 && split.tracks?.first?.clips.count == 2,
                  "Split keeps the original and newly created clips selected")
        guard let right = split.tracks?.first?.clips.last else { throw Failure(message: "Missing right clip") }
        let moved = TimelineClipPlacement(tracks: [], clips: [
            .init(source: right.id, id: right.id, track: track.id,
                  frame: right.startFrame + UInt64(project.sampleRateHz))
        ])
        try check(playback.place(moved), "Leave a silent gap before merging")
        try await wait(for: "move before merge", in: playback) { playback.takeClipEdit()?.tracks != nil }
        let merge = try await execute(request(.merge, split.incoming ?? []))
        guard let merged = merge.incoming?.first else { throw Failure(message: "Missing merged clip") }
        let mergeWaveforms = await playback.takeWaveforms()
        guard let asset = merge.assets?.first, let waveform = mergeWaveforms[asset.id] else {
            throw Failure(message: "Merged audio must publish a source waveform")
        }
        try check(waveform.channels.count == 2 && waveform.frameCount == original.lengthFrames + UInt64(project.sampleRateHz),
                  "The compound source retains both stereo channels and the gap duration")
        let gapBin = Int(Double(waveform.binCount) * 1.5 * Double(project.sampleRateHz) / Double(waveform.frameCount))
        try check(waveform.channels.allSatisfy { channel in
            channel[gapBin].minimum == 0 && channel[gapBin].maximum == 0
                && channel[..<gapBin].contains { $0.maximum > 0 }
                && channel[(gapBin + 1)...].contains { $0.maximum > 0 }
        }, "Both channels show the merged clips with silence in the gap")
        let reversed = try await execute(request(.reverse, [merged]))
        try check(reversed.tracks?.first?.clips.first?.reversed == true, "Reverse applies to the merged clip")
        let muted = try await execute(request(.mute, [merged]))
        try check(muted.tracks?.first?.clips.first?.muted == true, "Disable mutes the selected clip")
        let deleted = try await execute(request(.delete, [merged]))
        try check(deleted.tracks?.first?.clips.isEmpty == true && deleted.incoming?.isEmpty == true,
                  "Delete removes the clip and clears its selection")
        try check(playback.changeHistory(redo: false), "Queue Undo for clip deletion")
        var undo: SoundDeskPlayback.TimingReply?
        try await wait(for: "undo clip deletion", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        try check(undo?.project?.tracks[0].clips.first?.id == merged, "Undo restores the deleted clip")
        _ = try await execute(request(.mute, [merged]))
        var normalize = request(.normalize, [merged])
        normalize.normalization = .init(measure: .samplePeak, target: -6, allowIncrease: true)
        _ = try await execute(normalize)
        let bounced = try await execute(request(.bounce, [merged]))
        try check(bounced.trackOrder?.count == project.tracks.count + 1 && bounced.incoming?.count == 1,
                  "Bounce inserts a new track and selects its rendered clip")
        let waveforms = await playback.takeWaveforms()
        try check(bounced.assets?.contains(where: { waveforms[$0.id] != nil }) == true,
                  "Generated audio is published with waveform peaks")
        let trackIDs = project.tracks[1...2].map(\.id)
        let trackBounce = TimelineClipCommandRequest(action: .bounce, clips: [], primary: nil,
                                                    track: trackIDs[0], frame: 0, bounceTracks: trackIDs)
        var noTracks = trackBounce
        noTracks.bounceTracks = []
        try check(!playback.canPerform(noTracks), "Track Bounce requires an eligible track")
        try check(playback.toggle(), "Start playback before Track Bounce")
        try await wait(for: "playback before track bounce", in: playback) {
            playback.status.playing && !playback.status.buffering
        }
        let rendered = try await execute(trackBounce)
        try check(playback.status.playing, "Track Bounce preserves the playback intent")
        try check(playback.pause(), "Pause after Track Bounce")
        try check(rendered.trackOrder?.count == project.tracks.count + 3 && rendered.incoming?.count == 2,
                  "Track Bounce renders both selected tracks in one edit")
        try check(rendered.tracks?.filter { trackIDs.contains($0.id) }
            .flatMap(\.clips).allSatisfy { $0.muted == true } == true,
                  "Track Bounce disables the source clips")
        try check(playback.changeHistory(redo: false), "Undo Track Bounce")
        var bounceUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "track bounce undo", in: playback) {
            bounceUndo = await playback.takeHistory()
            return bounceUndo != nil
        }
        try check(bounceUndo?.project?.tracks.count == project.tracks.count + 1
            && bounceUndo?.project?.tracks.filter { trackIDs.contains($0.id) }
                .flatMap(\.clips).allSatisfy { $0.muted != true } == true,
                  "One Undo removes both renders and restores the source clips")
        let path = manifest.deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("audio/bass.wav").path
        let importRequest = TimelineClipCommandRequest(action: .importAudio, clips: [], primary: nil,
                                                       track: nil, frame: 0, path: path)
        let imported = try await execute(importRequest)
        try check(imported.incoming?.count == 1 && imported.trackOrder?.count == project.tracks.count + 2,
                  "Import creates a track and clip for external audio")
        try check(playback.editTracks(.init(operation: .add, kind: "midi")),
                  "Queue a MIDI track for Add pattern")
        var trackReply: SoundDeskPlayback.TrackMoveReply?
        try await wait(for: "MIDI track", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply != nil
        }
        guard let midi = trackReply?.selection?.first?.track else { throw Failure(message: "Missing MIDI track") }
        let midiCatalog = SoundDeskPlayback.catalogs()
        guard let defaults = midiCatalog.midiOptionsDefaults,
              var options = midiCatalog.midiOptions(for: trackReply?.tracks?.first { $0.id == midi }?.midiOptions) else {
            throw Failure(message: "Missing Rust MIDI defaults")
        }
        func setScale(_ options: SoundDeskProject.Track.MIDIInput, _ stage: String) async throws
            -> SoundDeskProject.Track.MIDIInput? {
            try check(playback.editTracks(.init(operation: .midiScale, trackId: midi, midiInput: options)), stage)
            var reply: SoundDeskPlayback.TrackMoveReply?
            try await wait(for: stage, in: playback) {
                reply = playback.takeTrackMove()
                return reply != nil
            }
            guard let track = reply?.tracks?.first(where: { $0.id == midi }) else { return nil }
            return midiCatalog.midiOptions(for: track.midiOptions)
        }
        try check(options == defaults, "A new Swift MIDI track uses the options provided by Rust")
        options.root = 6
        let rootOnly = try await setScale(options, "Set only Root on a default MIDI track")
        try check(rootOnly == options, "A Root-only edit retains the Rust scale and snapping defaults")
        let sparse = try JSONDecoder().decode(SoundDeskProject.Track.SavedMIDIOptions.self, from: Data("{\"root\":3}".utf8))
        var alternateCatalog = midiCatalog
        var alternate = defaults
        alternate.scale = "lydian"
        alternate.snap.toggle()
        alternateCatalog.midiOptionsDefaults = alternate
        alternate.root = 3
        try check(alternateCatalog.midiOptions(for: sparse) == alternate,
                  "Sparse saved options use the catalog defaults and retain the saved Root")

        options.scale = "dorian"
        options.snap = true
        let appliedScale = try await setScale(options, "Set native piano roll scale and snapping")
        try check(appliedScale?.root == 6 && appliedScale?.scale == "dorian" && appliedScale?.snap == true,
                  "The MIDI scale uses the shared track options")
        options.root = nil
        let rootOff = try await setScale(options, "Turn MIDI Root off")
        try check(rootOff != nil && rootOff?.root == nil && rootOff?.scale == "dorian" && rootOff?.snap == true,
                  "Turning Root off preserves scale and snapping")
        let pattern = try await execute(.init(action: .addPattern, clips: [], primary: nil, track: midi, frame: 0))
        guard let midiClip = pattern.incoming?.first, let originalMIDI = pattern.assets?.first?.id else {
            throw Failure(message: "Missing MIDI pattern")
        }
        let noteID = UUID()
        let note = try await editMIDI([.init(clip: midiClip, notes: [
            .init(id: noteID, startTick: 120, lengthTicks: 240, pitch: 64, velocity: 80)
        ])])
        let changedMIDI = note.assets?.first
        try check(changedMIDI?.id != originalMIDI && changedMIDI?.midiPattern?.notes.first?.id == noteID
            && changedMIDI?.midiPattern?.notes.first?.velocity == 80, "Piano roll adds a note to a new MIDI source")
        guard let drawnAsset = changedMIDI?.id else { throw Failure(message: "Missing edited MIDI source") }
        let draft = SoundDeskProject.Asset.MIDI.Note(id: UUID(), startTick: 180, lengthTicks: 60, pitch: 64, velocity: 90)
        let preview = playback.previewMIDIDraw(asset: drawnAsset, note: draft)
        try check(preview?.map(\.startTick) == [120, 180, 240]
            && preview?.map(\.lengthTicks) == [60, 60, 120]
            && preview?.first?.id == noteID && preview?.contains(draft) == true,
            "A draw inside a note previews both surviving fragments")
        let tap = SoundDeskProject.Asset.MIDI.Note(id: draft.id, startTick: 480, lengthTicks: 120, pitch: 64, velocity: 90)
        let restoredPreview = playback.previewMIDIDraw(asset: drawnAsset, note: tap)
        try check(restoredPreview?.map(\.startTick) == [120, 480] && restoredPreview?.first?.lengthTicks == 240,
                  "Moving the draft away restores the original note before commit")
        let midiSplitFrame = UInt64(project.clock.referenceFrame(tick: 240))
        for mode in MIDIPreferences.NoteSplit.allCases {
            let splitMIDI = try await execute(.init(action: .split, clips: [midiClip], primary: midiClip, track: midi,
                                                    frame: midiSplitFrame, midiNoteSplit: mode))
            guard let rightID = splitMIDI.incoming?.last, rightID != midiClip,
                  let rightClip = splitMIDI.tracks?.first(where: { $0.id == midi })?.clips.first(where: { $0.id == rightID }),
                  let rightPattern = splitMIDI.assets?.first(where: { $0.id == rightClip.assetId })?.midiPattern else {
                throw Failure(message: "Missing right-hand MIDI split pattern")
            }
            try check(rightPattern.notes.count == (mode == .split ? 1 : 0), "Apply the selected MIDI note split preference")
            try check(playback.changeHistory(redo: false), "Undo the MIDI clip split")
            try await wait(for: "MIDI split undo", in: playback) { await playback.takeHistory()?.project != nil }
        }
        let copyID = UUID()
        _ = try await editPlacement(.init(tracks: [], clips: [
            .init(source: midiClip, id: copyID, track: midi, frame: UInt64(project.sampleRateHz))
        ]))
        let group = try await editMIDI([midiClip, copyID].map { id in
            .init(clip: id, remove: [noteID], notes: [
                .init(id: noteID, startTick: 240, lengthTicks: 240, pitch: 67, velocity: 92)
            ])
        })
        let editedPatterns = group.assets?.compactMap(\.midiPattern) ?? []
        try check(editedPatterns.count == 2 && editedPatterns.allSatisfy { $0.notes.first?.pitch == 67 },
                  "One piano roll edit updates notes on both clips, even when they share a source and note ID")
        try check(playback.changeHistory(redo: false), "Undo grouped note edits")
        var noteUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "grouped note edit undo", in: playback) {
            noteUndo = await playback.takeHistory()
            return noteUndo != nil
        }
        let restored = noteUndo?.project?.tracks.first { $0.id == midi }?.clips ?? []
        try check(restored.count == 2 && restored.allSatisfy { $0.assetId == changedMIDI?.id },
                  "Undo restores both clips' shared original pattern")
        let copies = [midiClip, copyID].map { clip in
            TimelineClipPlacement.MIDIChanges(clip: clip, notes: [
                .init(id: UUID(), startTick: 240, lengthTicks: 240, pitch: 64, velocity: 80)
            ], preserveOverlaps: true)
        }
        let copiedNotes = try await editMIDI(copies)
        let copiedAssets = copiedNotes.assets ?? []
        let copiedClips = copiedNotes.tracks?.first { $0.id == midi }?.clips ?? []
        let selection = TimelineClipPlacement.MIDIChanges.copySelection(in: copies)
        try check(selection?.count == 2 && selection?.allSatisfy { copy in
            guard let clip = copiedClips.first(where: { $0.id == copy.clip }),
                  let notes = copiedAssets.first(where: { $0.id == clip.assetId })?.midiPattern?.notes
            else { return false }
            return notes.count == 2 && notes.contains { $0.id == copy.note } && notes.contains { $0.id == noteID }
        } == true, "Grouped note copies publish the exact selection IDs and keep the overlapping originals")
        try check(TimelineClipPlacement.MIDIChanges.copySelection(in: [.init(clip: midiClip, remove: [noteID], notes: copies[0].notes)]) == nil,
                  "A note move does not replace selection with copy IDs")
        try check(playback.changeHistory(redo: false), "Undo grouped note copies")
        try await wait(for: "grouped note copy undo", in: playback) { await playback.takeHistory()?.project != nil }
        try await checkMIDIPatternTitleDrag(trackID: midi, in: playback)
        let emptied = try await editMIDI([midiClip, copyID].map { .init(clip: $0, remove: [noteID]) })
        try check(emptied.assets?.count == 2
            && emptied.assets?.allSatisfy { $0.midiPattern?.notes.isEmpty == true } == true,
                  "Piano roll deletes notes across both selected clips")
        let neighbors = emptied.tracks?.first(where: { $0.id == midi })?.clips ?? []
        let gapFrame = (neighbors.map(\.endFrame).max() ?? 0) + UInt64(project.sampleRateHz)
        let gapNote = SoundDeskProject.Asset.MIDI.Note(id: UUID(), startTick: 0, lengthTicks: 240, pitch: 64, velocity: 100)
        let gap = TimelineClipPlacement(tracks: [], clips: [], midiGap: .init(track: midi, frame: gapFrame, note: gapNote))
        try check(playback.place(gap), "Draw a note in a gap on the MIDI track")
        var gapReply: TimelineClipPlacement.Reply?
        try await wait(for: "insert MIDI gap note", in: playback) {
            gapReply = playback.takeClipEdit()
            return gapReply != nil
        }
        let gapClips = gapReply?.tracks?.first(where: { $0.id == midi })?.clips ?? []
        try check(gapReply?.destination == midi && gapReply?.assets?.first?.midiPattern?.notes == [gapNote] &&
                  gapClips.contains { $0.id == gapReply?.incoming?.first && $0.startFrame == gapFrame } &&
                  neighbors.allSatisfy(gapClips.contains), "Publish the gap clip and note in one edit without touching neighboring clips")
        try check(playback.place(gap), "Submit a stale gap draw")
        try await wait(for: "reject an occupied MIDI gap", in: playback) {
            gapReply = playback.takeClipEdit()
            return gapReply != nil
        }
        try check(gapReply?.error != nil && gapReply?.tracks == nil, "Reject a gap draw that overlaps an existing clip")
        try check(playback.changeHistory(redo: false), "Undo the gap clip and its note together")
        try await wait(for: "undo insert MIDI gap note", in: playback) {
            await playback.takeHistory()?.project?.tracks.first(where: { $0.id == midi })?.clips == neighbors
        }
        try check(playback.editTracks(.init(operation: .add, kind: "beat")), "Queue a beat track")
        try await wait(for: "beat track", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply != nil
        }
        guard let beat = trackReply?.selection?.first?.track else { throw Failure(message: "Missing beat track") }
        try check(playback.editTracks(.init(operation: .addSubtrack, trackId: beat)), "Create a beat editor row")
        try await wait(for: "beat subtrack", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply != nil
        }
        guard let subtrack = trackReply?.selection?.first?.subtrack else { throw Failure(message: "Missing beat subtrack") }
        let first = try await execute(.init(action: .addPattern, clips: [], primary: nil, track: beat, frame: 0))
        guard let firstClip = first.tracks?.first?.clips.first else { throw Failure(message: "Missing first beat clip") }
        let second = try await execute(.init(action: .addPattern, clips: [], primary: nil, track: beat,
                                             frame: firstClip.endFrame))
        guard let secondID = second.incoming?.first else { throw Failure(message: "Missing second beat clip") }
        let beatMerge = try await execute(.init(action: .merge, clips: [firstClip.id, secondID],
                                                primary: secondID, track: beat, frame: 0))
        try check(beatMerge.assets?.first?.beatPattern?.pattern.bars == 2 && beatMerge.incoming == [firstClip.id],
                  "Merge combines compatible beat patterns and keeps the first clip selected")
        let hit = try await edit(.init(operation: .beatStep, clip: firstClip.id, id: subtrack, tick: 240, velocity: 92))
        try check(hit.assets?.first?.beatPattern?.pattern.steps.first?.velocity == 92,
                  "Beat editor turns on the selected step with its velocity")
        guard let beatSource = hit.tracks?.first(where: { $0.id == beat })?.clips.first,
              let token = playback.copyClips(.clips([beatSource.id])) else {
            throw Failure(message: "Missing beat clip clipboard")
        }
        let pasteFrame = beatSource.endFrame + UInt64(project.sampleRateHz)
        try check(playback.canPasteClips(token) && playback.pasteClips(token, to: beat, at: pasteFrame),
                  "The Beat Editor can paste to the track it displays")
        var beatPaste: TimelineClipPlacement.Reply?
        try await wait(for: "paste a beat clip", in: playback) {
            beatPaste = playback.takeClipEdit()
            return beatPaste != nil
        }
        let pastedClips = beatPaste?.tracks?.first(where: { $0.id == beat })?.clips ?? []
        try check(pastedClips.contains(beatSource) && pastedClips.contains {
            $0.id != beatSource.id && $0.assetId == beatSource.assetId && $0.startFrame == pasteFrame
        }, "Paste keeps the source Beat pattern and places a new clip at the playhead")
        try check(playback.changeHistory(redo: false), "Undo the Beat Editor paste")
        try await wait(for: "Beat Editor paste undo", in: playback) {
            await playback.takeHistory()?.project?.tracks.first(where: { $0.id == beat })?.clips == [beatSource]
        }
        let maximumBeatLength = UInt64(project.clock.referenceFrame(tick: 16 * 3840))
        try check(playback.beatClipLengthBounds(beatSource.id) == 1...maximumBeatLength
            && playback.beatClipLengthBounds(midiClip) == nil, "Clip length uses the shared Beat trim bounds")
        let growth = UInt64(project.clock.referenceFrame(tick: 3840))
        let extendedLength = beatSource.lengthFrames + growth
        guard let extend = TimelineClipPlacement.Edge.beatLength(of: beatSource, to: extendedLength) else {
            throw Failure(message: "Missing Beat trim request")
        }
        let grow = TimelineClipPlacement(tracks: [], clips: [], edge: extend)
        try check(playback.preview(grow)?.tracks?.first?.clips.first?.lengthFrames == extendedLength,
                  "A valid Clip length request previews the shared trim")
        let beforeGrowth = try await playback.loadDocument()
        try check(beforeGrowth.tracks.first(where: { $0.id == beat })?.clips == [beatSource],
                  "A Clip length preview leaves the saved trim and source unchanged")
        let extended = try await editPlacement(grow)
        try check(extended.assets?.first?.beatPattern?.pattern.bars == 3
            && extended.assets?.first?.beatPattern?.pattern.steps.first?.startTick == 240,
                  "Extending Clip length grows only the active pattern and preserves its hits")
        try check(playback.changeHistory(redo: false), "Undo the Clip length extension")
        try await wait(for: "Beat clip length Undo", in: playback) {
            await playback.takeHistory()?.project?.tracks.first(where: { $0.id == beat })?.clips == [beatSource]
        }
        let repeatEdit = TimelineClipPlacement.Edge(kind: .repeat, primary: beatSource.id, clips: [beatSource.id],
                                                   left: false, delta: Int64(growth))
        let repeatReply = try await editPlacement(.init(tracks: [], clips: [], edge: repeatEdit))
        guard let looped = repeatReply.tracks?.first?.clips.first,
              let shrink = TimelineClipPlacement.Edge.beatLength(of: looped, to: beatSource.lengthFrames) else {
            throw Failure(message: "Missing looped Beat clip length request")
        }
        try check(playback.beatClipLengthBounds(looped.id)?.lowerBound == beatSource.lengthFrames
            && shrink.kind == .repeat, "Looped Clip length uses the repeat cycle as its minimum")
        let repeated = try await editPlacement(.init(tracks: [], clips: [], edge: shrink))
        try check(repeated.tracks?.first?.clips.first == beatSource,
                  "Shortening a loop restores one cycle and retains the source")
        try check(playback.editTracks(.init(operation: .addSubtrack, trackId: beat)), "Add a second subtrack for Mixer reordering")
        try await wait(for: "second beat subtrack", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply != nil
        }
        guard let other = trackReply?.selection?.first?.subtrack else { throw Failure(message: "Missing second subtrack") }
        try check(playback.editTracks(.init(operation: .beatPitch, trackId: beat, subtrackId: subtrack, pitch: 48)),
                  "Set a beat subtrack's trigger pitch")
        try await wait(for: "beat trigger pitch", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply?.tracks?.first { $0.id == beat }?.beat?.subtracks.first { $0.id == subtrack }?.triggerPitch == 48
        }
        try check(playback.editTracks(.init(operation: .beatStops, trackId: beat, subtrackId: subtrack, stops: [other])),
                  "Set a beat subtrack's Stops target")
        try await wait(for: "beat Stops", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply?.tracks?.first { $0.id == beat }?.beat?.subtracks.first { $0.id == subtrack }?.stops == [other]
        }
        let sampler = try await playback.document(.init(operation: .beatSample, path: path, subtrack: other))
        try check(sampler.project?.tracks.first { $0.id == beat }?.beat?.subtracks.first { $0.id == other }?
            .instrument?.layers?.first?.state["sampler"]?.object?["input"]?.object != nil,
                  "Dropping an audio file prepares the beat subtrack Sampler")
        let fromClip = try await playback.document(.init(operation: .beatSample, clip: imported.incoming?.first, subtrack: subtrack))
        try check(fromClip.project?.tracks.first { $0.id == beat }?.beat?.subtracks.first { $0.id == subtrack }?
            .instrument?.layers?.first?.state["sampler"]?.object?["input"]?.object != nil,
                  "Dropping an arranged audio clip prepares its visible range for the beat subtrack")

        try check(playback.editTracks(.init(operation: .reorderSubtracks, selection: [subtrack], trackId: beat, index: 1)),
                  "Move the first beat subtrack after the second")
        try await wait(for: "Mixer subtrack reorder", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply != nil
        }
        let reorderedBeat = trackReply?.tracks?.first { $0.id == beat }
        try check(reorderedBeat?.beat?.subtracks.map(\.id) == [other, subtrack]
            && reorderedBeat?.clips.first?.assetId == hit.assets?.first?.id,
                  "Reordering preserves subtrack identities and the beat clip's pattern")
        let stroke = try await edit(.init(operation: .beatSteps, clip: firstClip.id, steps: [
            .init(id: subtrack, tick: 0, velocity: 127),
            .init(id: subtrack, tick: 240, velocity: 53),
            .init(id: subtrack, tick: 480, velocity: 1)
        ]))
        try check(stroke.assets?.first?.beatPattern?.pattern.steps.map(\.velocity) == [127, 53, 1],
                  "A beat velocity stroke adds and updates several hits in one edit")
        try check(playback.changeHistory(redo: false), "Undo the velocity stroke")
        var strokeUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "beat velocity stroke undo", in: playback) {
            strokeUndo = await playback.takeHistory()
            return strokeUndo != nil
        }
        try check(strokeUndo?.project?.tracks.first { $0.id == beat }?.clips.first?.assetId == hit.assets?.first?.id,
                  "Undo restores the beat source before the stroke")
        let toggled = try await edit(.init(operation: .beatSteps, clip: firstClip.id, steps: [
            .init(id: subtrack, tick: 240, velocity: nil),
            .init(id: other, tick: 480, velocity: 100)
        ]))
        let toggledSteps = toggled.assets?.first?.beatPattern?.pattern.steps ?? []
        try check(toggledSteps.count == 1 && toggledSteps.first?.subtrackId == other
            && toggledSteps.first?.startTick == 480 && toggledSteps.first?.velocity == 100,
                  "An On/Off stroke removes and adds hits on different rows in one edit")
        try check(playback.changeHistory(redo: false), "Undo the On/Off stroke")
        try await wait(for: "beat On/Off stroke undo", in: playback) {
            await playback.takeHistory()?.project?.tracks.first { $0.id == beat }?.clips.first?.assetId == beatSource.assetId
        }
        let coarse = try await edit(.init(operation: .beatGrid, clip: firstClip.id, bars: 1, resolution: .quarter))
        try check(coarse.assets?.first?.beatPattern?.pattern.resolution == .quarter
            && coarse.assets?.first?.beatPattern?.pattern.steps.first?.startTick == 240,
                  "Beat editor preserves hits hidden by a grid change")
        try await checkBeatSubtrackCommands(beat, in: playback)

        let keys = project.tracks[1]
        let source = keys.clips[0]
        let gainRequest = TimelineClipPlacement(tracks: [], clips: [],
            editor: .init(operation: .audioGain, clip: source.id, gainDb: -3))
        let pendingGain = TimelineClipPlacement.Pending(request: gainRequest, tracks: playback.preview(gainRequest)?.tracks)
        let displayed = pendingGain.track(over: keys, destination: nil)
        try check(displayed?.clips.first?.gainDb == -3 && keys.clips.first?.gainDb == source.gainDb,
                  "Show the submitted gain without modifying the confirmed clip")
        let gained = try await editPlacement(gainRequest)
        try check(displayed?.clips == gained.tracks?.first?.clips, "Publish the displayed clip settings")
        try check(gained.tracks?.first?.clips.first?.gainDb == -3, "Audio editor sets clip gain")
        let renamed = try await edit(.init(operation: .audioName, clip: source.id, name: "Edited Keys"))
        try check(renamed.tracks?.first?.clips.first?.name == "Edited Keys", "Clip options rename the clip")
        let transposed = try await edit(.init(operation: .audioTranspose, clip: source.id, transpose: 2))
        try check(transposed.tracks?.first?.clips.first?.transpose == 2,
                  "Clip options prepare transposed audio before committing")
        let channels = SoundDeskProject.Clip.Channels(left: false, right: true, inverted: true, swapped: true)
        let routed = try await edit(.init(operation: .audioChannels, clip: source.id, channels: channels))
        try check(routed.tracks?.first?.clips.first?.channels == channels,
                  "Clip options save the channel mask, swap, and polarity")
        let fade = SoundDeskProject.Clip.Fade(lengthFrames: 240, midpoint: 0.65, midpointPosition: 0.4)
        let shaped = try await edit(.init(operation: .audioFade, clip: source.id, left: true, fade: fade))
        try check(shaped.tracks?.first?.clips.first?.fades?.fadeIn.lengthFrames == 240
            && shaped.tracks?.first?.clips.first?.fades?.fadeIn.midpoint == 0.65
            && shaped.tracks?.first?.clips.first?.fades?.fadeIn.midpointPosition == 0.4,
                  "Clip options save the fade duration, shape, and position")
        try check(playback.changeHistory(redo: false), "Undo the fade settings edit")
        var fadeUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "clip options undo", in: playback) {
            fadeUndo = await playback.takeHistory()
            return fadeUndo != nil
        }
        let undoClip = fadeUndo?.project?.tracks.first { $0.id == keys.id }?.clips.first
        try check(undoClip?.fades == source.fades && undoClip?.channels == channels,
                  "Undo restores the fade and retains the previous channel edit")
        let otherSource = project.tracks[2].clips[0]
        let fadeGroup = try await edit(.init(operation: .audioFades, clip: source.id, left: true,
                                            clips: [source.id, otherSource.id],
                                            fadeChange: .init(durationDelta: 120, levelDelta: 0.05)))
        let faded = fadeGroup.tracks?.flatMap(\.clips) ?? []
        try check([source.id, otherSource.id].allSatisfy { id in
            let edge = faded.first(where: { $0.id == id })?.fades?.fadeIn
            return edge?.lengthFrames == 120 && edge?.midpoint == 0.55
        }, "One fade settings action updates both selected audio clips")
        try check(playback.changeHistory(redo: false), "Undo the grouped fade edit")
        var groupUndo: SoundDeskPlayback.TimingReply?
        try await wait(for: "group fade undo", in: playback) {
            groupUndo = await playback.takeHistory()
            return groupUndo != nil
        }
        let restoredFades = groupUndo?.project?.tracks.flatMap(\.clips) ?? []
        try check([source, otherSource].allSatisfy { clip in
            restoredFades.first(where: { $0.id == clip.id })?.fades == clip.fades
        }, "One Undo restores both fades")
        let start = source.startFrame + UInt64(project.sampleRateHz)
        let end = start + UInt64(project.sampleRateHz)
        let range = TimelineClipPlacement.RangeEdit(sources: [keys.id], start: start, end: end,
                                                     destinations: [keys.id], destinationStart: source.endFrame, copy: true)
        let copy = TimelineClipPlacement(tracks: [], clips: [], range: range)
        let copied = playback.preview(copy)?.tracks?.first?.clips ?? []
        let offset = (source.sourceOffsetFrame ?? 0) + start - source.startFrame
        try check(copied.count == 2 && copied.last?.sourceOffsetFrame == offset
            && copied.last?.lengthFrames == end - start, "Range copy keeps the original and preserves the slice's source offset")
        guard let token = playback.copyClips(.range(tracks: [keys.id], start: start, end: end)) else {
            throw Failure(message: "Missing time range clipboard")
        }
        let erase = TimelineClipPlacement(tracks: [], clips: [],
                                          range: .init(sources: [keys.id], start: start, end: end))
        try check(playback.place(erase), "Queue deletion of an interior time range")
        var cut: TimelineClipPlacement.Reply?
        try await wait(for: "delete time range", in: playback) {
            cut = playback.takeClipEdit()
            return cut != nil
        }
        let pieces = cut?.tracks?.first?.clips ?? []
        try check(pieces.count == 2 && pieces.first?.endFrame == start && pieces.last?.startFrame == end,
                  "Range Delete preserves the clips outside the selection")
        try check(playback.pasteClips(token, to: keys.id, at: source.endFrame), "Paste captured range after removing its source")
        var paste: TimelineClipPlacement.Reply?
        try await wait(for: "paste time range", in: playback) {
            paste = playback.takeClipEdit()
            return paste != nil
        }
        let pasted = paste?.tracks?.first?.clips.last
        try check(paste?.incoming == pasted.map { [$0.id] } && pasted?.startFrame == source.endFrame
            && pasted?.sourceOffsetFrame == offset && pasted?.lengthFrames == end - start,
                  "Clipboard paste at the playhead uses the captured source slice")
    }

    private static func checkBeatSubtrackCommands(_ track: UUID, in playback: SoundDeskPlayback) async throws {
        let project = try await playback.loadDocument()
        guard let original = project.tracks.first(where: { $0.id == track }),
              let rows = original.beat?.subtracks, rows.count == 2 else {
            throw Failure(message: "Missing Beat Editor test rows")
        }
        let ids = rows.map(\.id)

        func perform(_ edit: TrackEdit) async throws -> SoundDeskPlayback.TrackMoveReply {
            try check(playback.editTracks(edit), "Queue the Beat Editor subtrack command")
            var result: SoundDeskPlayback.TrackMoveReply?
            try await wait(for: edit.operation.rawValue, in: playback) {
                result = playback.takeTrackMove()
                return result != nil
            }
            guard let result else { throw Failure(message: "Missing Beat Editor command reply") }
            return result
        }

        func undo() async throws -> SoundDeskProject.Track? {
            try check(playback.changeHistory(redo: false), "Undo one Beat Editor command")
            var result: SoundDeskPlayback.TimingReply?
            try await wait(for: "Beat Editor command undo", in: playback) {
                result = await playback.takeHistory()
                return result != nil
            }
            return result?.project?.tracks.first { $0.id == track }
        }

        let rename = try await perform(.init(operation: .rename, trackId: track,
                                             subtrackId: ids[0], name: "Open hat"))
        try check(rename.error == nil && rename.tracks?.first(where: { $0.id == track })?
            .beat?.subtracks.first?.name == "Open hat", "Rename edits the requested subtrack")

        let duplicate = try await perform(.init(operation: .duplicateSubtracks,
                                                selection: Array(ids.reversed()), trackId: track))
        let copied = duplicate.tracks?.first { $0.id == track }
        let copies = copied?.beat?.subtracks ?? []
        try check(duplicate.error == nil && duplicate.selection == nil && copies.count == 4,
                  "Duplicate adds both copies and preserves the selection")
        try check(copies[0].id == ids[0] && copies[2].id == ids[1] && Set(copies.map(\.id)).count == 4,
                  "Copies follow their source rows in the original order and use fresh IDs")
        try check(copies[1].triggerPitch == rows[0].triggerPitch && copies[3].triggerPitch == rows[1].triggerPitch
            && copied?.clips == original.clips, "Copying subtracks preserves their pitch and leaves pattern clips unchanged")
        let moved = try await perform(.init(operation: .reorderSubtracks, selection: Array(ids.reversed()),
                                            trackId: track, index: 2))
        let movedTrack = moved.tracks?.first { $0.id == track }
        try check(moved.error == nil && movedTrack?.beat?.subtracks.map(\.id) == [copies[1].id, copies[3].id] + ids
            && movedTrack?.clips == original.clips,
                  "The Beat Editor moves nonadjacent subtracks together in their original order")
        let restoredMove = try await undo()
        try check(restoredMove?.beat?.subtracks.map(\.id) == copies.map(\.id),
                  "One Undo restores the whole subtrack order")
        let restored = try await undo()
        try check(restored?.beat?.subtracks.map(\.id) == ids && restored?.beat?.subtracks.first?.name == "Open hat",
                  "One Undo removes both copies while retaining the rename")

        let rejected = try await perform(.init(operation: .duplicateSubtracks, selection: [ids[0], UUID()], trackId: track))
        let afterRejection = try await playback.loadDocument()
        try check(rejected.error != nil && afterRejection.tracks.first(where: { $0.id == track })?.beat?.subtracks.map(\.id) == ids,
                  "An invalid subtrack rejects the complete duplicate edit")

        let deleted = try await perform(.init(operation: .deleteSubtracks, selection: ids, trackId: track))
        let remaining = deleted.tracks?.first { $0.id == track }
        try check(deleted.error == nil && remaining?.beat?.subtracks.isEmpty == true && remaining?.clips == original.clips,
                  "Deleting the selection leaves the Beat pattern clip in place")
        let restoredDelete = try await undo()
        try check(restoredDelete?.beat?.subtracks.map(\.id) == ids && restoredDelete?.clips == original.clips,
                  "One Undo restores both subtracks and their pattern bindings")

        let row = SoundDeskProject.Row.ID(track: track, subtrack: ids[0])
        try check(playback.mix(row, TimelineAudioGain, -6), "Queue Beat subtrack gain")
        try await wait(for: "Beat subtrack gain snapshot", in: playback) {
            guard let project = try? await playback.loadDocument() else { return false }
            let updated = project.tracks.first { $0.id == track }?.beat?.subtracks ?? []
            return updated.first?.instrument?.main?.gainDb == -6
                && updated.last?.instrument?.main?.pan == rows.last?.instrument?.main?.pan
                && updated.last?.instrument?.main?.gainDb == rows.last?.instrument?.main?.gainDb
        }
        guard let output = rows[0].instrument?.output?.id else { throw Failure(message: "Missing Beat subtrack output") }
        let pan = CatalogUnitEdit(kind: .components, entries: [], track: ids[0],
                                          instrument: .init(operation: .parameter, owner: output,
                                                            path: ["pan"], value: .number(-0.5)))
        playback.previewEffect(pan)
        let preview = try await playback.loadDocument()
        try check(preview.tracks.first { $0.id == track }?.beat?.subtracks.first?.instrument?.main?.pan
            == rows[0].instrument?.main?.pan, "Pan preview leaves the Beat subtrack settings unchanged")
        try check(playback.changeTiming(.catalogUnits(pan)), "Commit the Beat subtrack Pan preview")
        var panReply: SoundDeskPlayback.TimingReply?
        try await wait(for: "Beat subtrack pan commit", in: playback) {
            panReply = await playback.takeTimingEdit()
            return panReply != nil
        }
        let panned = panReply?.project?.tracks.first { $0.id == track }?.beat?.subtracks ?? []
        try check(panReply?.error == nil && panned.first?.instrument?.main?.pan == -0.5
            && panned.first?.instrument?.main?.gainDb == -6
            && panned.last?.instrument?.main?.pan == rows.last?.instrument?.main?.pan,
                  "Pan release commits to the selected subtrack and keeps its gain")

        let clip = original.clips[0]
        let hit = TimelineClipPlacement.EditorEdit(operation: .beatStep, clip: clip.id, id: ids[0], tick: 0, velocity: 127)
        try check(playback.place(.init(tracks: [], clips: [], editor: hit)), "Add a hit for the Beat subtrack meter")
        var hitReply: TimelineClipPlacement.Reply?
        try await wait(for: "the meter test hit", in: playback) {
            hitReply = playback.takeClipEdit()
            return hitReply != nil
        }
        try check(hitReply?.error == nil, hitReply?.error ?? "Prepare the meter test hit")
        try check(playback.setMasterGain(-1000) && playback.seek(clip.startFrame) && playback.toggle(),
                  "Play the Beat subtrack with Master silenced")
        try await wait(for: "Beat subtrack peak", in: playback) {
            let meter = playback.meter(for: ids[0])
            return meter.heldLeft > 0 && meter.heldRight > 0
        }
        try check(playback.pause(), "Pause with the Beat subtrack peak held")
        try await wait(for: "paused Beat subtrack", in: playback) {
            let meter = playback.meter(for: ids[0])
            return !playback.status.playing && meter.left == 0 && meter.right == 0 && meter.heldLeft > 0
        }
        try check(playback.resetMeter(for: ids[0]), "Reset the Beat subtrack meter")
        try await wait(for: "Beat subtrack meter reset", in: playback) { playback.meter(for: ids[0]) == .init() }
        try check(playback.setMasterGain(project.master.gainDb), "Restore Master Gain")
    }

    private static func checkWholeClipClipboard(_ manifest: URL) async throws {
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "clip clipboard project", in: playback) { playback.status.ready }
        let project = try await playback.loadDocument()
        let first = project.tracks[0]
        func reply(for description: String) async throws -> TimelineClipPlacement.Reply {
            var result: TimelineClipPlacement.Reply?
            try await wait(for: description, in: playback) {
                result = playback.takeClipEdit()
                return result != nil
            }
            guard let result else { throw Failure(message: "Missing clip edit reply") }
            try check(result.error == nil, result.error ?? description)
            return result
        }

        func undo() async throws -> SoundDeskProject? {
            try check(playback.changeHistory(redo: false), "Queue clipboard Undo")
            var result: SoundDeskPlayback.TimingReply?
            try await wait(for: "clipboard Undo", in: playback) {
                result = await playback.takeHistory()
                return result != nil
            }
            return result?.project
        }

        let source = project.tracks[2].clips[0]
        let laterStart = source.startFrame + UInt64(project.sampleRateHz) / 4
        try check(playback.place(.init(tracks: [], clips: [
            .init(source: source.id, id: source.id, track: project.tracks[2].id, frame: laterStart)
        ])), "Stagger the clipboard test clips")
        let moved = try await reply(for: "stagger clipboard test clips")
        guard let last = moved.tracks?.first, let laterClip = last.clips.first else {
            throw Failure(message: "Missing staggered clipboard clip")
        }
        let sources = [first.clips[0], laterClip]
        let selection = TimelineClipPlacement.ClipboardSelection.clips(sources.reversed().map(\.id))
        guard let copied = playback.copyClips(selection) else { throw Failure(message: "Missing whole-clip clipboard") }
        try check(playback.canPasteClips(copied) && !playback.canPasteClips(UUID().uuidString),
                  "The Edit menu accepts only the current clip clipboard token")
        let frame = project.lastFrame + UInt64(project.sampleRateHz)
        let anchor = sources.map(\.startFrame).min() ?? 0

        func checkPaste(_ result: TimelineClipPlacement.Reply, keptSources: Bool) throws {
            let pastedTracks = result.tracks ?? []
            let ids = result.incoming ?? []
            try check(pastedTracks.map(\.id) == [first.id, last.id] && result.destination == first.id && ids.count == 2,
                      "Paste preserves the tracks and the intervening track gap")
            for (track, (source, id)) in zip(pastedTracks, zip(sources, ids)) {
                var expected = source
                expected.id = id
                expected.startFrame = frame + (source.startFrame - anchor)
                try check(id != source.id && track.clips.contains(expected), "Paste recreates the full clip with a fresh ID")
                try check(track.clips.contains(source) == keptSources, "Paste respects the preceding copy or cut")
            }
        }

        try check(playback.pasteClips(copied, to: first.id, at: frame), "Paste copied clips")
        try checkPaste(await reply(for: "paste copied clips"), keptSources: true)
        _ = try await undo()

        try check(playback.place(.init(tracks: [], clips: [], cut: selection)), "Cut clips on multiple tracks")
        let cut = try await reply(for: "cut selected clips")
        let remaining = cut.tracks?.flatMap(\.clips).map(\.id) ?? []
        try check(cut.tracks?.map(\.id) == [first.id, last.id] && sources.allSatisfy { !remaining.contains($0.id) },
                  "One Cut removes the complete selection")
        guard let token = cut.clipboardToken else { throw Failure(message: "Cut did not publish a clipboard token") }
        try check(playback.canPasteClips(token) && !playback.canPasteClips(copied),
                  "A cut replaces the token used to enable Paste")
        try check(playback.pasteClips(token, to: first.id, at: frame), "Paste cut clips")
        try checkPaste(await reply(for: "paste cut clips"), keptSources: false)
        _ = try await undo()
        let restored = try await undo()
        try check(restored?.tracks[0].clips == first.clips && restored?.tracks[2].clips == last.clips,
                  "One Undo restores the full cut selection to its original tracks")
    }

    private static func checkAudioDefaults(_ manifest: URL) async throws {
        let catalog = try await AudioPreferences.Catalog.load()
        try check(catalog.sampleRates.contains(44_100) && catalog.bufferSizes.contains(256),
                  "Publish the shared sample rates and buffer sizes")
        let quality = AudioPreferences.Quality(sampleRateHz: 44_100, bufferSizeFrames: 256)
        let data = try await SoundDeskPlayback.demoManifest(manifest, quality: quality)
        let demo = try await SoundDeskProject.load(manifest, manifest: data)
        let serialized = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        try check(demo.sampleRateHz == 44_100 && demo.lastFrame == 529_200,
                  "Apply the default sample rate without changing the arrangement duration")
        try check(serialized?["buffer_size_frames"] as? Int == 256, "Apply the default buffer size")
        let playback = try playbackFixture(manifest: manifest, accessURL: nil, demoQuality: quality,
                                            transport: .init(seek: .fast, cache: .light))
        playback.setCacheInteraction(true)
        try await wait(for: "demo audio defaults", in: playback) { playback.status.ready }
        let waveforms = await playback.takeWaveforms()
        let clip = demo.tracks[0].clips[0]
        try check(waveforms[clip.assetId]?.frameCount == clip.lengthFrames,
                  "The playback worker prepares audio at the same rate as the demo timeline")
        try check(playback.changeTiming(.catalogUnits(.init(kind: .effects, entries: ["daw.chorus"], track: nil))),
                  "Add a history-dependent effect to the seek cache fixture")
        var timing: SoundDeskPlayback.TimingReply?
        try await wait(for: "the seek-cache chorus fixture", in: playback) {
            timing = await playback.takeTimingEdit()
            return timing != nil
        }
        try check(timing?.project?.master.effects?.last?.unit.typeId == "daw.chorus",
                  "The seek cache fixture includes processing history")
        try await Task.sleep(for: .milliseconds(850))
        let deferred = await playback.memoryDetails()
        try check(deferred?.performance?.checkpoints == 0, "Pointer interaction defers optional seek preparation")
        playback.setCacheInteraction(false)
        try await wait(for: "idle seek cache", in: playback) {
            let memory = await playback.memoryDetails()
            return !playback.status.playing && memory?.profile == "Light"
                && memory?.checkpointLimit == 32 * 1024 * 1024 && (memory?.performance?.checkpoints ?? 0) > 0
        }
        try check(playback.configureTransport(.init(seek: .exact, cache: .responsive)),
                  "Change native playback seek and cache modes before opening audio output")
        let idleMemory = await playback.memoryDetails()
        try check(idleMemory?.profile == "Responsive" && idleMemory?.checkpointLimit == 256 * 1024 * 1024
            && (idleMemory?.performance?.checkpoints ?? 0) > 0,
            "A larger profile retains idle checkpoints")
        let frame = UInt64(demo.sampleRateHz) + 1
        try check(playback.seek(frame), "Seek to an exact frame with the new setting")
        try await wait(for: "configured seek", in: playback) { playback.status.frame == frame }
        let memory = await playback.memoryDetails()
        try check(memory?.profile == "Responsive" && memory?.checkpointLimit == 256 * 1024 * 1024
                  && memory?.modelBytes ?? 0 > 0 && memory?.audioBytes ?? 0 > 0,
                  "Memory details reflect the selected cache and the prepared session")
        try check(playback.toggle(), "Start Exact playback from the prepared seek cache")
        try await wait(for: "Exact playback from the selected frame", in: playback) {
            playback.status.playing && playback.status.frame > frame
        }
        try check(playback.configureTransport(.init(seek: .fast, cache: .balanced)),
                  "Change the settings during playback")
        let playingMemory = await playback.memoryDetails()
        try check(playingMemory?.profile == "Balanced" && playingMemory?.checkpointLimit == 128 * 1024 * 1024
            && playback.status.playing, "The new cache profile applies without stopping playback")
        try check(playback.pause(), "Pause the playback settings check")
        try await wait(for: "pause after changing playback settings", in: playback) { !playback.status.playing }
        try check(playback.changeHistory(redo: false), "Undo the only project edit in the seek-cache fixture")
        var undone: SoundDeskPlayback.TimingReply?
        try await wait(for: "undo after changing playback settings", in: playback) {
            undone = await playback.takeHistory()
            return undone != nil
        }
        try check(undone?.project != nil && undone?.project?.master.effects?.map(\.id) == demo.master.effects?.map(\.id),
                  "Changing seek and cache settings leaves the effect insertion as the last project edit")
    }

    private static func checkFinderDrop(_ manifest: URL) async throws {
        let playback = try playbackFixture(manifest: manifest, accessURL: nil)
        try await wait(for: "file-drop project", in: playback) { playback.status.ready }
        let project = try await playback.loadDocument()
        let source = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString + ".wav")
        defer { try? FileManager.default.removeItem(at: source) }
        try writeMonoSource(source)
        let prepared = await SoundDeskPlayback.probeAudioFile(source, sampleRate: project.sampleRateHz)
        guard let prepared, let frames = prepared.frames, prepared.waveform?.frameCount == frames else {
            throw Failure(message: "Missing native file waveform preview")
        }
        let track = project.tracks[0]
        let original = track.clips[0]
        let start = original.startFrame + UInt64(project.sampleRateHz)
        let ghost = UUID()
        let asset = UUID()
        let newTrack = UUID()
        var fragmentIDs: [UUID: UUID] = [:]
        func preview(at frame: UInt64) throws -> SoundDeskProject.Track {
            let file = TimelineClipPlacement.FilePreview(track: track.id, newTrack: newTrack, clip: ghost,
                asset: asset, frame: frame, frames: frames, name: source.lastPathComponent, path: source.path, prepared: true)
            guard var lane = playback.preview(.init(tracks: [], clips: [], file: file))?.tracks?.first else {
                throw Failure(message: "Missing prepared audio drop preview")
            }
            file.keepFragmentIDs(in: &lane, from: track, ids: &fragmentIDs)
            return lane
        }
        let firstPreview = try preview(at: start)
        let nextPreview = try preview(at: start + 1)
        try check(firstPreview.clips.count == 3 && firstPreview.clips.map(\.id) == nextPreview.clips.map(\.id)
                  && nextPreview.clips[1].id == ghost && nextPreview.clips[1].startFrame == start + 1
                  && nextPreview.clips[2].startFrame == start + 1 + frames,
                  "Moving a Finder ghost preserves view IDs for the ghost and its uncovered neighbors")
        let request = TimelineClipPlacement(tracks: [], clips: [], command: .init(action: .dropAudio, clips: [],
              primary: nil, track: track.id, frame: start, path: source.path))
        try check(playback.importAudio(source, using: request, prepared: prepared), "Queue audio file drop")
        var reply: TimelineClipPlacement.Reply?
        try await wait(for: "file drop", in: playback) {
            reply = playback.takeClipEdit()
            return reply != nil
        }
        let clips = reply?.tracks?.first?.clips ?? []
        try check(reply?.error == nil && clips.count == 3 && clips[1].startFrame == start
                  && clips[1].lengthFrames == frames && reply?.incoming == [clips[1].id]
                  && clips.last?.sourceOffsetFrame == start - original.startFrame + frames,
                  "Drop overwrites only the selected range and selects the incoming clip")
        try check(playback.changeHistory(redo: false), "Undo file drop")
        var undo: SoundDeskPlayback.TimingReply?
        try await wait(for: "file drop undo", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        try check(undo?.project?.tracks.first?.clips == track.clips, "Undo restores the original clip")
    }

    private static func checkPlacement(_ project: SoundDeskProject, waveforms: [UUID: SoundDeskProject.Waveform],
                                       in playback: SoundDeskPlayback) async throws {
        try await checkEditorTitleDrag(in: playback)
        let track = project.tracks[0]
        let clip = track.clips[0]
        let newID = UUID()
        let start = UInt64(project.sampleRateHz) / 2
        let duplicate = TimelineClipPlacement(
            tracks: [], clips: [.init(source: clip.id, id: newID, track: track.id, frame: start)]
        )
        let preview = playback.preview(duplicate)?.tracks?.first?.clips
        try check(preview?.map(\.id) == [clip.id, newID], "Preview shows original and copy")
        try check(preview?.first?.lengthFrames == start, "Copy previews the trimmed source")
        let trimmed = preview?.first.flatMap { waveforms[$0.assetId]?.segment(for: $0) }
        try check(trimmed?.binCount == 32, "Preview crops the trimmed waveform")
        try check(playback.preview(duplicate)?.tracks?.first?.clips == preview, "Preview leaves the arrangement alone")
        try check(playback.place(duplicate), "Queue clip duplication")
        var reply: TimelineClipPlacement.Reply?
        try await wait(for: "clip duplication", in: playback) {
            reply = playback.takeClipEdit()
            return reply != nil
        }
        try check(reply?.tracks?.first?.clips == preview, "Duplication matches the preview")

        let incompatible = UUID()
        let rejected = TimelineClipPlacement(
            tracks: [.init(id: incompatible, kind: "midi")],
            clips: [.init(source: newID, id: newID, track: incompatible, frame: 0)]
        )
        try check(playback.preview(rejected) == nil, "Reject audio on a MIDI track")

        let destination = UUID()
        let move = TimelineClipPlacement(
            tracks: [.init(id: destination, kind: "audio")],
            clips: [.init(source: newID, id: newID, track: destination, frame: 0)]
        )
        try check(playback.preview(move)?.tracks?.last?.clips.first?.id == newID, "Preview an empty-lane move")
        try check(playback.place(move), "Queue clip move")
        try await wait(for: "clip move", in: playback) {
            reply = playback.takeClipEdit()
            return reply != nil
        }
        try check(reply?.tracks?.last?.clips.first?.id == newID, "Move keeps the clip identity")

        try check(playback.setMetronome(false), "Disable metronome before verifying the moved clip")
        try check(playback.seek(0), "Seek to the moved clip")
        try check(playback.toggle(), "Play the moved clip")
        try await wait(for: "moved clip signal on its new track", in: playback) {
            playback.meter(for: destination).left > 0.001
        }
        try check(playback.pause(), "Pause after verifying the moved clip")
        try await checkEdgeEdits(project, primary: newID, track: destination, in: playback)
    }

    private static func checkEditorTitleDrag(in playback: SoundDeskPlayback) async throws {
        let project = try await playback.loadDocument()
        let tracks = Array(project.tracks.prefix(2))
        let sources = tracks.map { TimelineClipPlacement.MoveSource(clip: $0.clips[0], track: $0.id, neighbors: $0.clips) }
        let geometry = TimelineClipSnapGeometry(clock: project.clock, scale: 100, sampleRate: project.sampleRateHz)
        let shift = UInt64(project.sampleRateHz) * 30
        let plan = TimelineClipPlacement.moveWithinTracks(sources, translation: 3_000, geometry: geometry, free: true, copy: false)
        let copy = TimelineClipPlacement.moveWithinTracks(sources, translation: 3_000, geometry: geometry, free: true, copy: true)
        guard let request = plan.placement, let duplicate = copy.placement,
              let moved = playback.preview(request)?.tracks, let copied = playback.preview(duplicate)?.tracks else {
            throw Failure(message: "Missing Audio Editor group drag previews")
        }
        try check(duplicate.clips.map(\.id) == sources.map(\.copyID), "Keep copy identities stable during title dragging")
        for source in sources {
            let expected = source.clip.startFrame + shift
            try check(moved.first { $0.id == source.track }?.clips.contains {
                $0.id == source.clip.id && $0.startFrame == expected
            } == true, "Title dragging moves each clip on its own track")
            let copies = copied.first { $0.id == source.track }?.clips ?? []
            try check(copies.contains(source.clip) && copies.contains { $0.id == source.copyID && $0.startFrame == expected },
                      "Option title dragging previews the original and its copy")
        }
        try check(playback.place(request), "Commit the Audio Editor group move")
        var reply: TimelineClipPlacement.Reply?
        try await wait(for: "Audio Editor group move", in: playback) {
            reply = playback.takeClipEdit()
            return reply != nil
        }
        try check(reply?.tracks?.map(\.clips) == moved.map(\.clips), "Group move matches the preview")
        try check(playback.changeHistory(redo: false), "Queue Undo for the Audio Editor group move")
        var undo: SoundDeskPlayback.TimingReply?
        try await wait(for: "Audio Editor group move undo", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        try check(tracks.allSatisfy { track in undo?.project?.tracks.first { $0.id == track.id }?.clips == track.clips },
                  "One Undo restores all clips moved by the title drag")
    }

    private static func checkMIDIPatternTitleDrag(trackID: UUID, in playback: SoundDeskPlayback) async throws {
        let project = try await playback.loadDocument()
        guard let track = project.tracks.first(where: { $0.id == trackID }), track.clips.count == 2 else {
            throw Failure(message: "Missing the MIDI header drag fixture")
        }
        let sources = track.clips.map { TimelineClipPlacement.MoveSource(clip: $0, track: track.id, neighbors: track.clips) }
        let rate = Double(project.sampleRateHz)
        let geometry = TimelineClipSnapGeometry(clock: project.clock, scale: 100, sampleRate: project.sampleRateHz)
        let gridFrame = UInt64(project.clock.frame(at: 16).rounded())
        let points = Double(gridFrame) * geometry.scale / rate - 2
        let snap = TimelineClipPlacement.moveWithinTracks(sources, translation: points, geometry: geometry,
                                                         free: false, copy: false)
        let free = TimelineClipPlacement.moveWithinTracks(sources, translation: points, geometry: geometry,
                                                         free: true, copy: false)
        let option = TimelineClipPlacement.moveWithinTracks(sources, translation: points, geometry: geometry,
                                                           free: false, copy: true)
        guard let request = snap.placement, let copy = option.placement,
              let moved = playback.preview(request)?.tracks?.first(where: { $0.id == track.id })?.clips,
              let copied = playback.preview(copy)?.tracks?.first(where: { $0.id == track.id })?.clips else {
            throw Failure(message: "Missing the MIDI header move or copy preview")
        }
        try check(snap.snap?.delta == Double(gridFrame) && request.clips.first?.frame == gridFrame,
                  "MIDI title dragging snaps the group to the shared grid")
        try check(free.snap == nil && free.placement?.clips.first?.frame == gridFrame - UInt64(rate / 50),
                  "Shift bypasses MIDI group snapping")
        try check(moved.map(\.id) == track.clips.map(\.id) && moved.map(\.assetId) == track.clips.map(\.assetId) &&
                  moved.map(\.startFrame) == track.clips.map { $0.startFrame + gridFrame },
                  "The MIDI move keeps source content and the spacing between clips")
        try check(copied == track.clips + moved.enumerated().map { index, clip in
            var result = clip
            result.id = sources[index].copyID
            return result
        }, "Option previews both MIDI originals and fresh copies on their track")

        let first = track.clips[0]
        guard let trimBounds = playback.midiTrimBounds(first.id, false) else {
            throw Failure(message: "Missing the MIDI source trim limits")
        }
        let boundedTrim = geometry.edgeDelta(-Double(first.lengthFrames) * geometry.scale / rate,
                                            from: first.endFrame, snap: true, limits: trimBounds)
        try check(trimBounds.lowerBound > first.startFrame && trimBounds.contains(first.endFrame)
            && boundedTrim.frames == -(Int64(first.endFrame) - Int64(trimBounds.lowerBound)) && boundedTrim.target == nil,
            "A single MIDI trim clamps to the source's one-tick minimum without reporting a snap")

        try check(playback.place(request), "Commit the MIDI header move")
        var reply: TimelineClipPlacement.Reply?
        try await wait(for: "MIDI header move", in: playback) {
            reply = playback.takeClipEdit()
            return reply != nil
        }
        try check(reply?.error == nil && reply?.tracks?.first(where: { $0.id == track.id })?.clips == moved,
                  "The committed MIDI header move matches the preview")
        try check(playback.changeHistory(redo: false), "Undo the MIDI header move")
        var undo: SoundDeskPlayback.TimingReply?
        try await wait(for: "MIDI header move undo", in: playback) {
            undo = await playback.takeHistory()
            return undo != nil
        }
        try check(undo?.project?.tracks.first(where: { $0.id == track.id })?.clips == track.clips,
                  "One Undo restores the MIDI group")

        let last = track.clips[1]
        guard let loopBounds = playback.clipLoopBounds([last.id], false),
              let groupLeftBounds = playback.clipLoopBounds([last.id, first.id], true) else {
            throw Failure(message: "Missing the MIDI repeat limits")
        }
        try check(loopBounds.lowerBound == last.endFrame && groupLeftBounds == last.startFrame...last.startFrame,
                  "Group loop limits preserve the shared delta at project zero and the minimum repeat length")
        let distance = Double(last.lengthFrames) * geometry.scale / rate
        let loop = geometry.editEdge(distance - 2, clip: last, left: false, kind: .repeat,
                                     free: false, limits: loopBounds)
        let repeatRequest = TimelineClipPlacement(tracks: [], clips: [], edge: .init(kind: .repeat,
            primary: last.id, clips: [last.id], left: false, delta: loop.frames))
        let repeatedClip = playback.preview(repeatRequest)?.tracks?.first(where: { $0.id == track.id })?.clips.last
        try check(loop.target == Double(last.endFrame + last.lengthFrames)
            && repeatedClip?.lengthFrames == last.lengthFrames * 2
            && repeatedClip?.repeat?.lengthFrames == last.lengthFrames && repeatedClip?.assetId == last.assetId,
            "A MIDI header loop preview extends to a whole repeat and preserves its source")
        try check(playback.place(repeatRequest), "Commit the snapped MIDI header loop")
        reply = nil
        try await wait(for: "MIDI header loop", in: playback) {
            reply = playback.takeClipEdit()
            return reply != nil
        }
        try check(reply?.error == nil && reply?.tracks?.first(where: { $0.id == track.id })?.clips.last == repeatedClip,
                  "The committed MIDI loop matches the preview")
        try check(playback.changeHistory(redo: false), "Undo the MIDI header loop")
        try await wait(for: "MIDI header loop undo", in: playback) { await playback.takeHistory()?.project != nil }

        let trim = TimelineClipPlacement(tracks: [], clips: [], edge: .init(kind: .trim, primary: last.id,
            clips: [last.id], left: false, delta: Int64(rate)))
        let expanded = playback.preview(trim)
        let expandedClip = expanded?.tracks?.first(where: { $0.id == track.id })?.clips.last
        try check(expandedClip?.endFrame == last.endFrame + UInt64(rate) &&
                  expanded?.assets?.contains { $0.id == expandedClip?.assetId && $0.midiPattern != nil } == true,
                  "MIDI edge previews publish the expanded pattern with the new clip range")

        guard let placement = geometry.patternStart(at: Double(gridFrame) * geometry.scale / rate - 2,
                                                     clips: track.clips, snapClips: track.clips, free: false)
        else { throw Failure(message: "Could not find empty MIDI lane space") }
        let add = TimelineClipCommandRequest(action: .addPattern, clips: [], primary: nil, track: trackID,
                                             frame: placement.frame)
        try check(playback.place(.init(tracks: [], clips: [], command: add)), "Add a MIDI pattern at the snapped pointer")
        reply = nil
        try await wait(for: "MIDI lane pattern creation", in: playback) {
            reply = playback.takeClipEdit()
            return reply != nil
        }
        let created = reply?.tracks?.first(where: { $0.id == trackID })?.clips.last
        let asset = reply?.assets?.first { $0.id == created?.assetId }?.midiPattern
        try check(created?.startFrame == gridFrame && reply?.destination == trackID
            && reply?.incoming?.first == created?.id && asset?.lengthTicks == 960 && asset?.notes.isEmpty == true,
            "The empty lane command selects a one-beat pattern at the snapped position")
        try check(playback.changeHistory(redo: false), "Undo empty lane creation")
        try await wait(for: "MIDI lane pattern creation undo", in: playback) {
            await playback.takeHistory()?.project?.tracks.first(where: { $0.id == trackID })?.clips == track.clips
        }
    }

    private static func checkOpenedProjectWaveforms(_ manifest: URL, project: SoundDeskProject, original: Data) async throws {
        let files = FileManager.default
        let folder = try files.url(for: .itemReplacementDirectory, in: .userDomainMask,
                                   appropriateFor: files.temporaryDirectory, create: true)
        defer { try? files.removeItem(at: folder) }
        let openedManifest = folder.appending(path: "opened-project.json")
        let audio = manifest.deletingLastPathComponent().deletingLastPathComponent().appending(path: "audio")
        try files.copyItem(at: audio.appending(path: "keys.wav"), to: folder.appending(path: "keys.wav"))
        try writeMonoSource(folder.appending(path: "mono.wav"), impulse: 103)

        guard var document = try JSONSerialization.jsonObject(with: original) as? [String: Any],
              var assets = document["assets"] as? [[String: Any]], assets.count == 4
        else { throw Failure(message: "Invalid waveform fixture") }
        let paths = [audio.appending(path: "bass.wav").path, "keys.wav", "mono.wav", "missing.wav"]
        for (index, path) in paths.enumerated() {
            assets[index]["source"] = ["kind": "external", "path": path, "path_kind": index == 0 ? "absolute" : "relative"]
        }
        document["assets"] = assets
        let fixture = try JSONSerialization.data(withJSONObject: document)
        try fixture.write(to: openedManifest)

        let playback = try playbackFixture(manifest: openedManifest, accessURL: folder)
        try await wait(for: "opened project waveform preparation", in: playback, allowReadyWarnings: true) {
            playback.status.ready
        }
        let waveforms = await playback.takeWaveforms()
        try check(!playback.status.playing, "Waveforms are ready before playback")
        let clips = project.tracks.map { $0.clips[0] }
        try check(waveforms[clips[0].assetId]?.channels.count == 2, "Read absolute stereo source")
        guard let keys = waveforms[clips[1].assetId], keys.channels.count == 2,
              let blend = keys.segment(for: clips[1], localStart: 96_000, visibleLength: 24_000)
        else { throw Failure(message: "Read relative stereo source and crop its blend") }
        try check(keys.channels[0] != keys.channels[1] && blend.channels[0] != blend.channels[1],
                  "Relative stereo source keeps distinct channels through the blend")
        try check(waveforms[clips[2].assetId]?.channels.count == 1 && waveforms[clips[2].assetId]?.frameCount == 4_096,
                  "Keep one channel and use the actual frame count for a replaced mono source")
        // A single transient inside one 256-frame overview block must stay narrow at both occurrences.
        let repeated = SoundDeskProject.Clip(id: clips[2].id, assetId: clips[2].assetId, name: "Pulse",
            startFrame: 0, lengthFrames: 4096, sourceOffsetFrame: 64, stretch: nil,
            repeat: .init(lengthFrames: 2048, phaseFrame: 7), color: nil, muted: nil,
            reversed: false, gainDb: nil, fades: nil)
        for column in [8, 520] {
            let detail = playback.editorColumns(repeated, columns: (column - 2)..<(column + 2), framesPerPoint: 4)
            try check(detail?.channels.count == 1 && detail?.channels.first?.map(\.maximum) == [0.25, 1, 1, 0.25],
                      "Audio Editor must read the visible source frames at column \(column) across repeats")
        }
        let zoomed = playback.editorColumns(repeated, columns: 1039..<1042, framesPerPoint: 2)
        try check(zoomed?.channels.first?.map(\.maximum) == [1, 1, 0.25],
                  "Zoom must resolve the same transient at the new column width")
        let stereo = playback.editorColumns(clips[1], columns: 0..<1024, framesPerPoint: 128)
        try check(stereo?.channels.count == 2 &&
                  stereo?.channels.first?.map(\.maximum) != stereo?.channels.last?.map(\.maximum),
                  "Audio Editor must preserve distinct stereo peaks beyond the overview resolution")
        try check(waveforms[clips[3].assetId] == nil &&
                  playback.editorColumns(clips[3], columns: 0..<8, framesPerPoint: 4) == nil,
                  "Missing sources have no waveform")
        let duplicate = await playback.takeWaveforms()
        try check(duplicate.isEmpty, "Publish source previews once")
        try check(Data(contentsOf: openedManifest) == fixture, "Preparing previews preserves the opened project")
    }

    private static func checkLayerSampleClip(_ manifest: URL) async throws {
        let folder = recoveryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var document = try JSONSerialization.jsonObject(with: Data(contentsOf: manifest)) as! [String: Any]
        var tracks = document["tracks"] as! [[String: Any]]
        var clips = tracks[0]["clips"] as! [[String: Any]]
        clips[0]["source_offset_frame"] = 480
        clips[0]["length_frames"] = 6_000
        clips[0]["repeat"] = ["length_frames": 2_400, "phase_frame": 300]
        clips[0]["stretch"] = ["source_frames": 1, "output_frames": 2]
        tracks[0]["clips"] = clips
        document["tracks"] = tracks
        var assets = document["assets"] as! [[String: Any]]
        for index in assets.indices {
            var source = assets[index]["source"] as! [String: Any]
            if source["path_kind"] as? String == "relative", let path = source["path"] as? String {
                source["path"] = manifest.deletingLastPathComponent().appending(path: path).standardizedFileURL.path
                source["path_kind"] = "absolute"
                assets[index]["source"] = source
            }
        }
        document["assets"] = assets
        let fixture = folder.appending(path: "project.json")
        try JSONSerialization.data(withJSONObject: document).write(to: fixture)

        let playback = try playbackFixture(manifest: fixture, accessURL: folder)
        let original = try await playback.loadDocument()
        guard let clip = original.tracks.first?.clips.first else { throw Failure(message: "Missing sample source clip") }
        try check(playback.editTracks(.init(operation: .add, kind: "midi")), "Queue the Sampler track")
        var trackReply: SoundDeskPlayback.TrackMoveReply?
        try await wait(for: "Sampler track", in: playback) {
            trackReply = playback.takeTrackMove()
            return trackReply != nil
        }
        guard let track = trackReply?.selection?.first?.track else { throw Failure(message: "Missing Sampler track") }
        try check(playback.changeTiming(.catalogUnits(.init(kind: .components, entries: ["daw.sampler"], track: track))),
                  "Install Sampler")
        var unitReply: SoundDeskPlayback.TimingReply?
        try await wait(for: "Sampler installation", in: playback) {
            unitReply = await playback.takeTimingEdit()
            return unitReply != nil
        }
        guard let layer = unitReply?.project?.tracks.first(where: { $0.id == track })?.instrument?.layers?.first else {
            throw Failure(message: "Missing Sampler layer")
        }
        let reply = try await playback.document(.init(operation: .layerSample, clip: clip.id, track: track, layer: layer.id))
        guard let updated = reply.project, let sampler = updated.tracks.first(where: { $0.id == track })?
            .instrument?.layers?.first?.state["sampler"]?.object, let input = sampler["input"]?.object else {
            throw Failure(message: "Missing assigned Sampler input")
        }
        try check(input["asset_id"]?.choice.flatMap(UUID.init(uuidString:)) == clip.assetId
            && input["source_offset_frame"]?.number == 480 && input["length_frames"]?.number == 6_000
            && input["repeat"]?.object?["length_frames"]?.number == 2_400 && input["repeat"]?.object?["phase_frame"]?.number == 300
            && input["stretch"]?.object?["source_frames"]?.number == 1 && input["stretch"]?.object?["output_frames"]?.number == 2,
                  "Native clip assignment preserves trim, repeats, and stretch")
        try check(sampler["start_frame"]?.number == 0 && sampler["end_frame"]?.number == 6_000
            && updated.tracks.first?.clips == original.tracks.first?.clips && updated.assets.count == original.assets.count,
                  "Sampler selects the full visible clip and preserves the arrangement and source set")
    }

    private static func writeMonoSource(_ url: URL, impulse: Int? = nil) throws {
        guard let format = AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 1),
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 4_096),
              let channel = buffer.floatChannelData?[0]
        else { throw Failure(message: "Allocate mono fixture") }
        buffer.frameLength = buffer.frameCapacity
        for index in 0..<Int(buffer.frameLength) {
            channel[index] = index.isMultiple(of: 2) ? 0.25 : -0.25
        }
        if let impulse { channel[impulse] = 1 }
        let file = try AVAudioFile(forWriting: url, settings: format.settings)
        try file.write(from: buffer)
    }

    private static func checkCrossfadeShading() throws {
        for left in [false, true] {
            let fade = SoundDeskProject.Clip.Fade(lengthFrames: 100, midpoint: 0.7, midpointPosition: 0.35, crossfade: true)
            let geometry = TimelineFadeGeometry(fade: fade, left: left, edge: 100, titleHeight: 20,
                                                bodyHeight: 50, pointsPerFrame: 1)
            let masks = geometry.attenuationMasks(primary: geometry.curvePoints(),
                                                   opposing: geometry.curvePoints(opposing: true))
            for (progress, expected) in [(CGFloat(0.15), 2), (0.85, 0)] {
                let source = geometry.point(at: progress)
                let neighbor = geometry.point(at: progress, opposing: true)
                let between = CGPoint(x: source.x, y: (source.y + neighbor.y) / 2)
                try check(masks.filter { $0.contains(between) }.count == expected,
                          "Crossfade shades the extension side of the blend")
                let top = (geometry.titleHeight + min(source.y, neighbor.y)) / 2
                let bottom = (geometry.titleHeight + geometry.bodyHeight + max(source.y, neighbor.y)) / 2
                for outside in [top, bottom] {
                    let point = CGPoint(x: source.x, y: outside)
                    try check(masks.filter { $0.contains(point) }.count == 1,
                              "Crossfade shades each outer band once")
                }
            }
        }
    }

    private static func checkEdgeEdits(_ project: SoundDeskProject, primary: UUID, track: UUID,
                                       in playback: SoundDeskPlayback) async throws {
        let rate = UInt64(project.sampleRateHz)
        let original = project.tracks[0].clips[0].lengthFrames
        func edge(_ kind: TimelineClipPlacement.Edge.Kind, left: Bool, delta: Int64,
                  level: Double = 0) -> TimelineClipPlacement {
            TimelineClipPlacement(tracks: [], clips: [],
                                  edge: .init(kind: kind, primary: primary, clips: [primary],
                                              left: left, delta: delta, levelDelta: level))
        }
        func apply(_ request: TimelineClipPlacement, _ name: String) async throws -> [SoundDeskProject.Clip] {
            let preview = playback.preview(request)?.tracks?.first(where: { $0.id == track })?.clips
            try check(preview != nil && playback.place(request), "Queue \(name)")
            var reply: TimelineClipPlacement.Reply?
            try await wait(for: name, in: playback) {
                reply = playback.takeClipEdit()
                return reply != nil
            }
            if let error = reply?.error { throw Failure(message: error) }
            let committed = reply?.tracks?.first(where: { $0.id == track })?.clips
            try check(committed == preview, "\(name) must match preview")
            return committed ?? []
        }

        let trim = try await apply(edge(.trim, left: false, delta: Int64(2 * rate) - Int64(original)), "trim")
        try check(trim.first?.lengthFrames == 2 * rate, "Trim preserves the opposite edge")
        let stretch = try await apply(edge(.stretch, left: false, delta: Int64(rate) / 2), "stretch")
        try check(stretch.first?.lengthFrames == 5 * rate / 2 && stretch.first?.stretch != nil,
                  "Stretch changes the duration and source mapping")
        let fade = try await apply(edge(.fadeDuration, left: true, delta: Int64(rate) / 8), "fade")
        try check(fade.first?.fades?.fadeIn.lengthFrames == rate / 8, "Fade starts inside the clip")

        let neighbor = project.tracks[1].clips[0]
        let neighborCopy = UUID()
        let join = rate
        _ = try await apply(.init(tracks: [], clips: [
            .init(source: neighbor.id, id: neighborCopy, track: track, frame: join)
        ]), "touching placement")
        let boundary = try await apply(edge(.boundary, left: false, delta: Int64(rate) / 8), "shared boundary")
        try check(boundary.count == 2 && boundary[0].endFrame == boundary[1].startFrame &&
                  boundary[1].startFrame == join + rate / 8, "Boundary changes both clips together")
        let crossfade = try await apply(edge(.fadeDuration, left: false, delta: Int64(rate) / 8), "crossfade")
        try check(crossfade.first?.fades?.fadeOut.crossfade == true &&
                  crossfade.first?.fades?.fadeOut.lengthFrames == rate / 8, "Crossfade extends into its neighbor")
        let layouts = TimelineCrossfadeLayout.resolve(crossfade, pointsPerFrame: 0.5)
        let extensionWidth = CGFloat(rate / 8) * 0.5
        try check(layouts[primary]?.trailingHeaderOffset == extensionWidth &&
                  layouts[neighborCopy]?.leadingHeaderOffset == extensionWidth,
                  "The crossfade owner's header extends to the receiving header")
        let shaped = try await apply(edge(.fadeShape, left: false, delta: -Int64(rate) / 32, level: 0.1), "crossfade shape")
        try check(shaped.first?.fades?.fadeOut.midpoint == 0.6 &&
                  shaped.first?.fades?.fadeOut.midpointPosition == 0.75, "Crossfade stores both shape coordinates")
    }

    private static func makeRecoveryFixture(_ root: URL, saveFirst: Bool) async throws {
        let playback = try playbackFixture(manifest: nil, accessURL: nil,
                                            recoveryRoot: root.appending(path: "Recovery"))
        defer { withExtendedLifetime(playback) {} }
        _ = try await playback.loadDocument()
        if saveFirst {
            _ = try await playback.saveAs(parent: root, name: "Manual save")
        }
        try check(playback.editTracks(.init(operation: .add, kind: "audio")), "Edit the project before autosave")
        try await wait(for: "the unsaved track", in: playback) { playback.status.project_modified }
        while true { try await Task.sleep(for: .seconds(1)) }
    }

    private static func checkCrashRecovery() async throws {
        let files = FileManager.default
        let root = files.temporaryDirectory.appending(path: "SoundDesk recovery smoke \(UUID())")
        var fixtures: [(AudioRecording.RecoveryAction, URL, Process)] = []
        defer {
            for (_, _, child) in fixtures where child.isRunning {
                kill(child.processIdentifier, SIGKILL)
                child.waitUntilExit()
            }
            try? files.removeItem(at: root)
        }
        for action in [AudioRecording.RecoveryAction.recover, .openSaved, .discard] {
            let folder = root.appending(path: action.rawValue)
            try files.createDirectory(at: folder, withIntermediateDirectories: true)
            let child = Process()
            child.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
            child.arguments = ["--crash-recovery-fixture", folder.path, action == .discard ? "unsaved" : "saved"]
            try child.run()
            fixtures.append((action, folder, child))
        }
        let deadline = ContinuousClock.now + .seconds(50)
        for (action, folder, child) in fixtures {
            let storage = folder.appending(path: "Recovery")
            var crashedSnapshot: URL?
            while true {
                try check(child.isRunning && ContinuousClock.now < deadline,
                          "Wait for the automatic snapshot before crashing the preview")
                crashedSnapshot = recoveryMetadata(in: storage).first
                if crashedSnapshot != nil { break }
                try await Task.sleep(for: .milliseconds(100))
            }
            kill(child.processIdentifier, SIGKILL)
            child.waitUntilExit()
            try check(child.terminationReason == .uncaughtSignal, "Interrupt the preview without a clean shutdown")

            let playback = try playbackFixture(manifest: nil, accessURL: nil, recoveryRoot: storage)
            _ = try await playback.loadDocument()
            try await wait(for: "the abandoned snapshot", in: playback) { playback.recordingRecoveries().count == 1 }
            let entry = playback.recordingRecoveries()[0]
            try check((entry.originalFolder != nil) == (action != .discard), "Offer last saved only for a saved project")
            let manualManifest = entry.originalFolder.map { URL(filePath: $0).appending(path: "project.json") }
            let original = try manualManifest.map { try Data(contentsOf: $0) }
            if action == .openSaved, let manualManifest {
                let unavailable = manualManifest.appendingPathExtension("offline")
                try files.moveItem(at: manualManifest, to: unavailable)
                try check(playback.resolveRecovery(entry.id, action: .openSaved), "Try opening an unavailable manual save")
                try await wait(for: "a failed manual open", in: playback) {
                    playback.takeRecoveryReply()?.error != nil
                }
                try check(playback.recordingRecoveries().map(\.id) == [entry.id], "Keep the snapshot when its manual save fails to open")
                try files.moveItem(at: unavailable, to: manualManifest)
            }
            try check(playback.resolveRecovery(entry.id, action: action), "Queue the selected recovery action")
            var reply: AudioRecording.RecoveryReply?
            try await wait(for: "the recovery reply", in: playback) {
                reply = playback.takeRecoveryReply()
                return reply != nil
            }
            try check(reply?.error == nil, reply?.error ?? "Resolve the snapshot")
            try check(reply?.opened == (action != .discard), "Discard keeps the current project open")
            try check(reply?.folder == (action == .openSaved ? entry.originalFolder : nil),
                      "Only the manual version opens in the original folder")
            let project = try await playback.loadDocument()
            try check(project.tracks.count == (action == .recover ? 1 : 0), "Recover only the requested version")
            try check(playback.status.project_modified == (action == .recover), "Recovered edits require Save As")
            try check(!playback.status.can_undo, "An ordinary snapshot starts a new history session")
            try check(playback.recordingRecoveries().isEmpty, "Remove the resolved snapshot from the list")
            try check(try manualManifest.map { try Data(contentsOf: $0) } == original, "Keep the manual manifest intact")
            if action == .recover {
                try check(recoveryMetadata(in: storage).contains { $0 != crashedSnapshot },
                          "Checkpoint the recovered work before opening it")
                _ = try await playback.saveAs(parent: folder, name: "Recovered save")
                try await wait(for: "retirement of the recovered checkpoint after Save As", in: playback) {
                    recoveryMetadata(in: storage).allSatisfy { $0 == crashedSnapshot }
                }
            }
            await playback.closeRecoveryStorage()
            let reopened = try playbackFixture(manifest: nil, accessURL: nil, recoveryRoot: storage)
            try await wait(for: "the next recovery scan", in: reopened) { reopened.status.recording_ready }
            try check(reopened.recordingRecoveries().isEmpty, "Do not offer the resolved snapshot after a clean quit")
            await reopened.closeRecoveryStorage()
        }
    }

    private static func recoveryMetadata(in storage: URL) -> [URL] {
        let files = FileManager.default.enumerator(at: storage, includingPropertiesForKeys: nil)
        return files?.compactMap { item in
            guard let url = item as? URL, url.lastPathComponent == "recovery.json",
                  let data = try? Data(contentsOf: url),
                  (try? JSONDecoder().decode(AudioRecording.Recovery.self, from: data)) != nil else { return nil }
            return url
        } ?? []
    }

    private static func wait(for operation: String, in playback: SoundDeskPlayback, allowReadyWarnings: Bool = false,
                             until done: () async -> Bool) async throws {
        let clock = ContinuousClock()
        let deadline = clock.now + .seconds(8)
        repeat {
            if let message = playback.takeError(), !allowReadyWarnings || !playback.status.ready {
                throw Failure(message: message)
            }
            if await done() { return }
            try await Task.sleep(for: .milliseconds(10))
        } while clock.now < deadline
        throw Failure(message: "Timed out waiting for \(operation)")
    }

    private static func check(_ condition: @autoclosure () throws -> Bool, _ message: String) throws {
        guard try condition() else { throw Failure(message: message) }
    }
}
