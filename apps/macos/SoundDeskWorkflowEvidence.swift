#if WORKFLOW_EVIDENCE
import AppKit
import SwiftUI

struct SoundDeskWorkflowScenario: Equatable {
    enum Workspace: String, CaseIterable { case timeline, instrument, mixer }

    let workspace: Workspace
    let catalog: CatalogKind
    var unitCase: UnitCase? = nil
    var samplerClipAction: SamplerClipAction? = nil
    var mixerFaderHeight: Double? = nil
    var showMixerEffectRows = false
    var showMixerEffectsLane = true
    var timelineTrackSize: Double? = nil
    var timelineDropSpace = false
    var groupGutter: TimelineGroupGutterStage? = nil
    var editorClip: UUID? = nil
    var fitAudioRepeat = false
    var clipOptions = false
    var editorPlayheadPreview: UInt64? = nil
    var midiHorizontalRailHovered = false
    var movePianoViewport = false
    var midiNoteDeletionSelection: Set<UUID>? = nil
    var moveEditorViewport = false
    var trackRenameLocation: TrackNameEdit.Location? = nil
    var arrangementPreview = false
    var clipRelease: TimelineClipReleaseStage? = nil
    var trackKeyboard: TrackKeyboardStart? = nil
    var editing: Editing? = nil
    var effects: EffectAction? = nil
    var componentCatalogDrop: UUID? = nil

    enum SamplerClipAction: Equatable { case moveInTimeline(UUID), begin, hover, release }

    struct TrackKeyboardStart: Equatable {
        let row: SoundDeskProject.Row.ID
        let request: UUID
    }

    enum Editing: Equatable {
        case select(SoundDeskProject.Row.ID, showEffects: Bool = false)
        case add(String)
        case inputMonitors(Set<UUID>, SoundDeskProject.Row.ID)
        case midiMonitor(SoundDeskProject.Row.ID, SoundDeskProject.Track.MIDIInput.Monitor)
        case rename(SoundDeskProject.Row.ID, String)
        case reorder(UUID, before: UUID)
        case group(Set<SoundDeskProject.Row.ID>)
        case ungroup(UUID)
        case remove(Set<SoundDeskProject.Row.ID>)
        case addSubtrack(UUID)
        case reorderSubtrack(UUID, UUID, index: Int)
        case createPattern(UUID)
        case placeClip(TimelineClipPlacement)
        case selectClips([UUID])
        case clipPower(context: UUID?)
        case instrument(UUID, InstrumentEdit)
        case installProvider(UUID, UUID, String, request: UUID)
    }

    enum EffectAction: Equatable {
        case add(String)
        case select([UUID])
        case expectSelection(UUID)
        case reorder(UUID, before: UUID)
        case remove(UUID)
        case edit(EffectEdit)
    }

    struct UnitCase: Decodable, Equatable {
        enum Page: String, Decodable { case effects, layer, lfos, envelopes, main }

        let image: String
        let track: UUID
        let page: Page
        let layer: UUID?

        var instrumentPage: InstrumentPage {
            switch page {
            case .layer: layer.map(InstrumentPage.layer) ?? .all
            case .lfos: .lfos
            case .envelopes: .envelopes
            case .effects, .main: .all
            }
        }
    }
}

extension EnvironmentValues {
    @Entry var soundDeskWorkflowScenario: SoundDeskWorkflowScenario?
}

struct SoundDeskWorkflowEvidence: View {
    @State private var windowReference = WindowReference()
    @State private var project: SoundDeskProject?
    @State private var playback: SoundDeskPlayback?
    @State private var editorAuditionEnabled = SoundDeskDefaults.shared.editorAudition
    @State private var fixtureID = "demo"
    @State private var editorViewportFolder: URL?
    @State private var pageFrameEnabled = true
    @State private var showingProjectSettings = false
    @State private var scenario: SoundDeskWorkflowScenario?
    @State private var display = DisplaySnapshot()
    @State private var samplerDropReply: SoundDeskDocumentReply?
    @State private var samplerDropError: String?
    private let theme = SoundDeskTheme.graphite
    private let accent = SoundDeskAccent.lime.color

    var body: some View {
        Group {
            if let playback, let project {
                SoundDeskWorkspace(project: project, playback: playback, accent: accent, theme: theme,
                             editorAuditionEnabled: $editorAuditionEnabled,
                             documentUpdate: nil, documentActivity: nil, documentExclusive: false,
                             sourceOperationRunning: false, sourceWarnings: [], sourceActionsAvailable: { _ in },
                             inputDevice: nil, midiConnected: false, recordingChanged: { _ in },
                             exportSelectionChanged: { _ in }, displaySnapshot: display,
                             recoveredProject: { _, _ in }, separationAvailable: false, separateClip: { _ in },
                             loadBeatSample: { _, _, _ in }, loadLayerSample: { track, layer, _, clip, _ in
                                 Task {
                                     do {
                                         samplerDropReply = try await playback.document(.init(operation: .layerSample,
                                                                                                clip: clip, track: track, layer: layer))
                                     } catch {
                                         samplerDropError = error.localizedDescription
                                     }
                                 }
                             })
                    .environment(\.editorViewportFolder, fixtureID == "demo" ? editorViewportFolder : nil)
                    .id(fixtureID)
                    // The editing checks can run while CI has another window in front.
                    .environment(\.appearsActive, true)
            } else {
                ProgressView()
            }
        }
        .frame(minWidth: 760, minHeight: 420)
        .modifier(SoundDeskPageFrame(settings: .init(enabled: pageFrameEnabled), accent: accent))
        .tint(accent)
        .environment(\.soundDeskThemePalette, theme.palette)
        .environment(\.soundDeskWorkflowScenario, scenario)
        .preferredColorScheme(.dark)
        .background(WindowReader(reference: windowReference))
        .sheet(isPresented: $showingProjectSettings) {
            if let project {
                ProjectSettingsDialog(project: project, location: editorViewportFolder, frameTint: nil,
                                      apply: { _ in showingProjectSettings = false },
                                      cancel: { showingProjectSettings = false })
                    .tint(accent)
            }
        }
        .task { await capture() }
    }

    @MainActor
    private func capture() async {
        // Use a dispatch deadline so a stalled capture cannot spend the CI job budget.
        let deadline = DispatchWorkItem {
            FileHandle.standardError.write(Data("Native workflow capture failed: Screenshot capture exceeded 15 minutes.\n".utf8))
            exit(EXIT_FAILURE)
        }
        DispatchQueue.global().asyncAfter(deadline: .now() + .seconds(900), execute: deadline)
        defer { deadline.cancel() }
        do {
            guard let path = ProcessInfo.processInfo.environment["DAW_WORKFLOW_SCREENSHOTS"],
                  let manifest = Bundle.main.url(forResource: "project", withExtension: "json", subdirectory: "demo") else {
                throw CocoaError(.fileNoSuchFile)
            }
            let output = URL(filePath: path, directoryHint: .isDirectory)
            let recovery = FileManager.default.temporaryDirectory.appending(
                path: "native-recovery-\(UUID())", directoryHint: .isDirectory)
            defer { try? FileManager.default.removeItem(at: recovery) }
            let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
            _ = try await playback.loadDocument()
            try await addTrack("midi", using: playback)
            try await addTrack("beat", using: playback)
            let initial = try await playback.loadDocument()
            guard let midi = initial.tracks.first(where: { $0.kind == "midi" }),
                  let beat = initial.tracks.first(where: { $0.kind == "beat" }) else {
                throw CocoaError(.fileReadCorruptFile)
            }
            let placement = try await place(MIDIVelocityFixture.addPattern(track: midi.id), using: playback)
            guard let clip = placement.tracks?.first(where: { $0.id == midi.id })?.clips.first else {
                throw CocoaError(.fileReadCorruptFile)
            }
            _ = try await place(MIDIVelocityFixture.notes(clip: clip.id), using: playback)
            try await editTrack(.init(operation: .addSubtrack, trackId: beat.id), using: playback)
            let beatPlacement = try await place(.init(tracks: [], clips: [],
                command: .init(action: .addPattern, clips: [], primary: nil, track: beat.id, frame: 0)), using: playback)
            guard let beatClip = beatPlacement.tracks?.first(where: { $0.id == beat.id })?.clips.first else {
                throw CocoaError(.fileReadCorruptFile)
            }
            try FileManager.default.createDirectory(at: recovery, withIntermediateDirectories: true)
            let savedFixture = try await playback.saveAs(parent: recovery, name: "Editor Viewports")
            guard let folder = savedFixture.folder else { throw CocoaError(.fileWriteUnknown) }
            let editorFolder = URL(filePath: folder, directoryHint: .isDirectory)
            editorViewportFolder = editorFolder
            defer { EditorViewportPreferences.clear(for: editorFolder) }
            self.project = try await playback.loadDocument()
            self.playback = playback

            for _ in 0..<100 {
                if windowReference.window?.isVisible == true { break }
                try await Task.sleep(for: .milliseconds(50))
            }
            guard let window = windowReference.window, window.isVisible else {
                throw CocoaError(.featureUnsupported)
            }
            logStage("Delete selected provider units")
            try await captureProviderDeletion(window, output: output, manifest: manifest, recovery: recovery)
            scenario = nil
            self.project = try await playback.loadDocument()
            self.playback = playback
            fixtureID = "demo"
            logStage("Select catalog items and toggle folders")
            try await captureCatalogClicks(window, output: output)
            try await captureProjectSettings(in: window, output: output)
            try captureSettingsSections(output: output)
            logStage("Capture Mixer stack overflow")
            try await captureMixerStackOverflow(window, output: output, manifest: manifest, recovery: recovery)
            self.project = try await playback.loadDocument()
            self.playback = playback
            fixtureID = "demo"
            try await requireKeyWindow(window, for: "instrument component drops")
            display.workflowComponentCapture = (window, {
                try await requireKeyWindow(window, for: "instrument component drops")
            }, { point in
                try clickWorkspace(at: point, in: window)
            }, { name in
                try save(window, to: output.appending(path: name + ".png"))
                print("SCREENSHOT \(name).png")
            })
            logStage("Instrument component drops")
            scenario = .init(workspace: .instrument, catalog: .components, componentCatalogDrop: midi.id)
            for _ in 0..<480 where display.workflowComponentDrop == nil {
                try await Task.sleep(for: .milliseconds(50))
            }
            display.workflowComponentCapture = nil
            guard let drop = display.workflowComponentDrop else {
                throw AudioPreferences.Error(message: "Instrument component drag workflow timed out.")
            }
            try drop.get()
            try save(window, to: output.appending(path: "instrument-component-drop.png"))
            print("SCREENSHOT instrument-component-drop.png")
            for workspace in SoundDeskWorkflowScenario.Workspace.allCases {
                for catalog in CatalogKind.allCases {
                    scenario = .init(workspace: workspace, catalog: catalog)
                    // Let SwiftUI apply the selection and lay out the workspace and toolbar.
                    try await Task.sleep(for: .milliseconds(250))
                    let name = "\(workspace.rawValue)-\(catalog.rawValue).png"
                    try save(window, to: output.appending(path: name))
                    print("SCREENSHOT \(name)")
                }
            }
            for (trackSize, height) in [(1.0, 42), (0.0, 22)] {
                scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: trackSize)
                try await Task.sleep(for: .milliseconds(250))
                guard display.display?.trackHeight?.value == trackSize else {
                    throw AudioPreferences.Error(message: "Timeline did not apply the \(height)-point track height.")
                }
                let name = "timeline-track-height-\(height).png"
                try save(window, to: output.appending(path: name))
                print("SCREENSHOT \(name)")
            }
            scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 2)
            try await Task.sleep(for: .milliseconds(250))
            guard let audioClip = initial.tracks.first(where: { $0.kind == "audio" })?.clips.first else {
                throw CocoaError(.fileReadCorruptFile)
            }
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: audioClip.id, clipOptions: true)
            try await Task.sleep(for: .milliseconds(500))
            try save(window, to: output.appending(path: "timeline-clip-options.png"))
            print("SCREENSHOT timeline-clip-options.png")
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: audioClip.id)
            try await Task.sleep(for: .milliseconds(500))
            try save(window, to: output.appending(path: "timeline-audio-editor.png"))
            print("SCREENSHOT timeline-audio-editor.png")
            scenario = .init(workspace: .timeline, catalog: .sources, timelineTrackSize: 3,
                             timelineDropSpace: true, editorClip: audioClip.id)
            try await Task.sleep(for: .milliseconds(850))
            try save(window, to: output.appending(path: "timeline-drop-space.png"))
            print("SCREENSHOT timeline-drop-space.png")
            for (editor, id, other) in [("audio", audioClip.id, beatClip.id), ("beat", beatClip.id, audioClip.id)] {
                scenario = .init(workspace: .timeline, catalog: .sources, editorClip: id)
                try await Task.sleep(for: .milliseconds(350))
                scenario?.moveEditorViewport = true
                try await Task.sleep(for: .milliseconds(350))
                let before = editor + "-viewport-before.png"
                try save(window, to: output.appending(path: before))
                print("SCREENSHOT " + before)
                for (away, hidden, stage) in [(id, true, "reopened"), (other, false, "returned")] {
                    scenario = .init(workspace: .timeline, catalog: .sources, editorClip: away, clipOptions: hidden)
                    try await Task.sleep(for: .milliseconds(350))
                    scenario = .init(workspace: .timeline, catalog: .sources, editorClip: id)
                    try await Task.sleep(for: .milliseconds(350))
                    let file = editor + "-viewport-" + stage + ".png"
                    try save(window, to: output.appending(path: file))
                    print("SCREENSHOT " + file)
                }
            }
            try await captureRepeatedAudio(window, output: output, manifest: manifest, recovery: recovery, clip: audioClip)
            try await Task.sleep(for: .milliseconds(300))
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip.id)
            try await Task.sleep(for: .milliseconds(500))
            try save(window, to: output.appending(path: "timeline-midi-editor.png"))
            print("SCREENSHOT timeline-midi-editor.png")
            scenario?.midiHorizontalRailHovered = true
            try await Task.sleep(for: .milliseconds(250))
            try save(window, to: output.appending(path: "timeline-midi-horizontal-scrollbar-hover.png"))
            print("SCREENSHOT timeline-midi-horizontal-scrollbar-hover.png")
            scenario?.midiHorizontalRailHovered = false
            scenario?.editorPlayheadPreview = 12_000
            try await Task.sleep(for: .milliseconds(250))
            try save(window, to: output.appending(path: "timeline-midi-editor-playhead-preview.png"))
            print("SCREENSHOT timeline-midi-editor-playhead-preview.png")
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip.id, movePianoViewport: true)
            try await Task.sleep(for: .milliseconds(350))
            try save(window, to: output.appending(path: "piano-viewport-before.png"))
            print("SCREENSHOT piano-viewport-before.png")
            for (options, name) in [(true, "piano-viewport-reopened"), (false, "piano-viewport-returned")] {
                scenario = .init(workspace: .timeline, catalog: .sources, editorClip: audioClip.id, clipOptions: options)
                try await Task.sleep(for: .milliseconds(350))
                scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip.id)
                try await Task.sleep(for: .milliseconds(350))
                try save(window, to: output.appending(path: name + ".png"))
                print("SCREENSHOT " + name + ".png")
            }
            guard let displayToSave = display.display, let expected = displayToSave.editorViewports else {
                throw CocoaError(.fileReadCorruptFile)
            }
            let portable = try await playback.saveAs(parent: recovery, name: "Portable Editor Views", display: displayToSave)
            guard let portableFolder = portable.folder,
                  let fixtureRoot = ProcessInfo.processInfo.environment["DAW_WORKFLOW_UNIT_FIXTURES"],
                  let handoffPath = ProcessInfo.processInfo.environment["DAW_EDITOR_VIEWPORT_SWIFT_MANIFEST"],
                  !handoffPath.isEmpty else {
                throw CocoaError(.fileWriteUnknown)
            }
            let portableManifest = URL(filePath: portableFolder).appending(path: "project.json")
            let fixtures = URL(filePath: fixtureRoot, directoryHint: .isDirectory)
            try Data(contentsOf: portableManifest).write(to: URL(filePath: handoffPath), options: .atomic)
            logStage("Restore viewports saved by Swift")
            try await capturePortableViewports(window, output: output, recovery: recovery,
                                               manifest: portableManifest, expected: expected, suffix: "project-reopened")
            let originalSize = window.contentView?.frame.size ?? window.frame.size
            window.setContentSize(NSSize(width: 1024, height: 674))
            logStage("Restore viewports saved by egui")
            try await capturePortableViewports(window, output: output, recovery: recovery,
                                               manifest: fixtures.appending(path: "editor-viewports-egui/project.json"),
                                               expected: nil, suffix: "from-egui")
            window.setContentSize(originalSize)
            logStage("Capture input monitoring")
            try await captureInputMonitoring(window, output: output, manifest: manifest, recovery: recovery)
            scenario = nil
            logStage("Restore the editing fixture")
            self.project = try await playback.loadDocument()
            self.playback = playback
            fixtureID = "demo"
            try await Task.sleep(for: .milliseconds(350))
            logStage("Rename Beat subtracks")
            try await captureSubtrackRename(window, output: output, playback: playback, track: beat.id, clip: beatClip.id)
            logStage("Delete MIDI notes")
            try await checkMIDINoteDeletion(window, playback: playback, clip: clip.id)
            logStage("Run the editing checklist")
            try await captureEditing(window, output: output, playback: playback, beat: beat.id)
            for (name, height) in [("mixer-resize-before", MixerStripMetrics.defaultFaderHeight),
                                   ("mixer-resize-after", MixerStripMetrics.defaultFaderHeight - 42)] {
                scenario = .init(workspace: .mixer, catalog: .sources, mixerFaderHeight: height)
                try await Task.sleep(for: .milliseconds(250))
                try save(window, to: output.appending(path: "\(name).png"))
                print("SCREENSHOT \(name).png")
            }
            try await captureMixerStack(window, output: output, manifest: manifest, recovery: recovery)
            try await captureTimelineGroupGutters(window, output: output, manifest: manifest, recovery: recovery)
            try await captureArrangementBorders(window, output: output, recovery: recovery)
            // Fit the unit strip and attached modulation plots in the same capture.
            window.setContentSize(NSSize(width: 1600, height: 800))
            try await captureSamplerDrop(window, output: output, manifest: manifest, recovery: recovery)
            try await captureUnits(window, output: output, recovery: recovery)
            print("Native workflow capture completed.")
            NSApp.terminate(nil)
        } catch {
            FileHandle.standardError.write(Data("Native workflow capture failed: \(error)\n".utf8))
            if let path = ProcessInfo.processInfo.environment["DAW_WORKFLOW_SCREENSHOTS"],
               let window = windowReference.window, window.isVisible {
                do {
                    let name = "native-workflow-failure.png"
                    try save(window, to: URL(filePath: path, directoryHint: .isDirectory).appending(path: name))
                    print("SCREENSHOT \(name)")
                } catch {
                    FileHandle.standardError.write(Data("Could not save the failure screenshot: \(error)\n".utf8))
                }
            }
            exit(EXIT_FAILURE)
        }
    }

    @MainActor
    private func captureInputMonitoring(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        typealias Workspace = SoundDeskWorkflowScenario.Workspace
        let monitorPlayback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                                     recoveryRoot: recovery.appending(path: "input-monitor"))
        _ = try await monitorPlayback.loadDocument()
        try await addTrack("midi", using: monitorPlayback)
        let loaded = try await monitorPlayback.loadDocument()
        scenario = nil
        project = loaded
        playback = monitorPlayback
        fixtureID = "input-monitor"
        try await Task.sleep(for: .milliseconds(350))
        let readyDeadline = ContinuousClock.now + .seconds(5)
        while !display.workflowCanEditTracks && ContinuousClock.now < readyDeadline {
            try await Task.sleep(for: .milliseconds(25))
        }
        guard display.workflowCanEditTracks else {
            throw AudioPreferences.Error(message: "The input monitoring fixture did not become editable.")
        }

        let audioTracks = loaded.tracks.filter { $0.kind == nil || $0.kind == "audio" }
        guard audioTracks.count >= 2, let midi = loaded.tracks.first(where: { $0.kind == "midi" }) else {
            throw AudioPreferences.Error(message: "Input monitoring evidence requires two Audio tracks and one MIDI track.")
        }
        let audioA = audioTracks[0].id, audioB = audioTracks[1].id
        for workspace in [Workspace.timeline, .mixer, .instrument] {
            for (stage, monitors, current) in [
                ("before", Set<UUID>(), audioA),
                ("after", Set([audioA, audioB]), audioB),
                ("off", Set<UUID>(), audioB)
            ] {
                scenario = .init(workspace: workspace, catalog: .effects,
                                 editing: .inputMonitors(monitors, .init(track: current)))
                let deadline = ContinuousClock.now + .seconds(5)
                while display.workflowInputMonitors != monitors && ContinuousClock.now < deadline {
                    try await Task.sleep(for: .milliseconds(25))
                }
                guard display.workflowInputMonitors == monitors else {
                    throw AudioPreferences.Error(message: "Input monitoring did not match the \(workspace.rawValue) \(stage) fixture.")
                }
                try await Task.sleep(for: .milliseconds(175))
                let name = "\(workspace.rawValue)-input-monitor-\(stage).png"
                try save(window, to: output.appending(path: name))
                print("SCREENSHOT \(name)")
            }
            for mode in [SoundDeskProject.Track.MIDIInput.Monitor.on, .off] {
                scenario = .init(workspace: workspace, catalog: .effects,
                                 editing: .midiMonitor(.init(track: midi.id), mode))
                _ = try await awaitEditedProject("set MIDI monitoring \(mode.rawValue)", using: monitorPlayback) {
                    $0.tracks.first(where: { $0.id == midi.id })?.midiOptions?.monitor == mode
                }
                let name = "\(workspace.rawValue)-midi-input-monitor-\(mode.rawValue).png"
                try save(window, to: output.appending(path: name))
                print("SCREENSHOT \(name)")
            }
        }
    }

    private func logStage(_ name: String) {
        FileHandle.standardError.write(Data("Native workflow stage: \(name)\n".utf8))
    }

    @MainActor
    private func capturePortableViewports(_ window: NSWindow, output: URL, recovery: URL,
                                          manifest: URL, expected: ProjectEditorViewports?, suffix: String) async throws {
        scenario = nil
        project = nil
        playback = nil
        try await Task.sleep(for: .milliseconds(250))
        let reopened = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        let loaded = try await reopened.loadDocument()
        guard let baseline = expected ?? loaded.display?.editorViewports else { throw CocoaError(.fileReadCorruptFile) }
        project = loaded
        playback = reopened
        fixtureID = suffix
        // Wait for the new workspace to install its tracks before selecting a clip.
        try await Task.sleep(for: .milliseconds(500))
        for (editor, before) in [("audio", baseline.audio), ("midi", baseline.midi), ("beat", baseline.beat)] {
            guard let before, let clip = loaded.tracks.first(where: { $0.kind == editor && !$0.clips.isEmpty })?.clips.first else {
                throw CocoaError(.fileReadCorruptFile)
            }
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip.id)
            func displayedViewport() -> ProjectEditorViewport? {
                let current = display.display?.editorViewports ?? .init()
                return editor == "audio" ? current.audio : editor == "midi" ? current.midi : current.beat
            }
            func matchesViewport() -> Bool {
                guard display.workflowEditorKind == editor, let after = displayedViewport(),
                      before.matches(after) else { return false }
                return editor != "beat" || display.workflowBeatOffsetY.map {
                    abs($0 - (before.verticalScroll ?? 0)) < 1
                } == true
            }
            let deadline = ContinuousClock.now + .seconds(5)
            while !matchesViewport() && ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(25))
            }
            guard matchesViewport() else {
                let after = displayedViewport()
                let beatPosition = display.workflowBeatOffsetY
                throw AudioPreferences.Error(message: "Project did not restore the \(editor) editor (\(suffix)). "
                    + "Expected \(before), displayed \(String(describing: after)), editor \(display.workflowEditorKind ?? "none"), "
                    + "visible Beat offset \(String(describing: beatPosition)).")
            }
            let file = editor + "-viewport-" + suffix + ".png"
            try save(window, to: output.appending(path: file))
            print("SCREENSHOT " + file)
        }
    }

    @MainActor
    private func captureRepeatedAudio(_ window: NSWindow, output: URL, manifest: URL, recovery: URL,
                                      clip: SoundDeskProject.Clip) async throws {
        let original = (project, self.playback, fixtureID)
        defer {
            scenario = nil
            (project, self.playback, fixtureID) = original
        }
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                             recoveryRoot: recovery.appending(path: "editor-repeat"))
        _ = try await playback.loadDocument()
        let reply = try await place(.init(tracks: [], clips: [], edge: .init(
            kind: .repeat, primary: clip.id, clips: [clip.id], left: false, delta: Int64(clip.lengthFrames))),
            using: playback)
        guard reply.tracks?.flatMap(\.clips).contains(where: { $0.id == clip.id && $0.repeat != nil }) == true else {
            throw CocoaError(.fileReadCorruptFile)
        }
        project = try await playback.loadDocument()
        self.playback = playback
        fixtureID = "editor-repeat"
        scenario = .init(workspace: .timeline, catalog: .sources)
        // Let the new workspace load its tracks before selecting the clip.
        try await Task.sleep(for: .milliseconds(300))
        scenario?.fitAudioRepeat = true
        scenario?.editorClip = clip.id
        try await Task.sleep(for: .milliseconds(500))
        let file = "timeline-audio-editor-repeat.png"
        let url = output.appending(path: file)
        try save(window, to: url)
        try checkRepeatedAudioOutline(url)
        print("SCREENSHOT \(file)")
    }

    private func checkRepeatedAudioOutline(_ url: URL) throws {
        guard let image = NSBitmapImageRep(data: try Data(contentsOf: url)) else { throw CocoaError(.fileReadCorruptFile) }
        // This fixture fits two cycles across the editor to the right of Clip Options.
        // Check points in both cycles on the same rows, using the workflow's lime accent.
        let columns = [0.29, 0.38, 0.46, 0.66, 0.76, 0.85].map { Int($0 * Double(image.pixelsWide)) }
        let rows = (image.pixelsHigh * 3 / 5..<image.pixelsHigh).filter { y in
            columns.allSatisfy { x in
                guard let pixel = image.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB) else { return false }
                return pixel.redComponent > 0.50 && pixel.greenComponent > 0.65
                    && pixel.greenComponent > pixel.redComponent && pixel.greenComponent - pixel.blueComponent > 0.20
            }
        }
        guard let first = rows.first, let last = rows.last, last - first > image.pixelsHigh / 10 else {
            throw AudioPreferences.Error(message: "The selected Audio Editor outline must span the original and repeated sections.")
        }
    }

    @MainActor
    private func captureArrangementBorders(_ window: NSWindow, output: URL, recovery: URL) async throws {
        guard let fixtures = ProcessInfo.processInfo.environment["DAW_WORKFLOW_UNIT_FIXTURES"] else {
            throw CocoaError(.fileNoSuchFile)
        }
        let manifest = URL(filePath: fixtures).appending(path: "arrangement-borders/project.json")
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        project = try await playback.loadDocument()
        self.playback = playback
        fixtureID = "arrangement-borders"
        scenario = .init(workspace: .timeline, catalog: .effects)
        try await Task.sleep(for: .milliseconds(500))
        let file = "timeline-arrangement-borders.png"
        try save(window, to: output.appending(path: file))
        print("SCREENSHOT \(file)")
        scenario?.arrangementPreview = true
        try await Task.sleep(for: .milliseconds(300))
        let preview = "timeline-arrangement-drag.png"
        try save(window, to: output.appending(path: preview))
        print("SCREENSHOT \(preview)")
        scenario?.arrangementPreview = false
    }

    @MainActor
    private func captureTimelineGroupGutters(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        project = try await playback.loadDocument()
        self.playback = playback
        fixtureID = "timeline-group-gutters"
        scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 0)
        try await Task.sleep(for: .milliseconds(500))

        func stage(_ value: TimelineGroupGutterStage) {
            scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 0, groupGutter: value)
        }
        func waitForGrouping(_ grouped: Bool) async throws {
            for _ in 0..<100 {
                if try await playback.loadDocument().tracks.contains(where: { $0.kind == "group" }) == grouped {
                    try await Task.sleep(for: .milliseconds(250))
                    return
                }
                try await Task.sleep(for: .milliseconds(50))
            }
            throw AudioPreferences.Error(message: "Timeline gutter fixture did not finish grouping.")
        }
        stage(.prepare)
        try await waitForGrouping(true)
        let original = try await playback.loadDocument().tracks.map(\.groupId)
        for (state, name) in [(TimelineGroupGutterStage.prepare, "before"), (.hold, "hold"), (.outside, "outside"),
                              (.enter, "enter"), (.leave, "leave")] {
            stage(state)
            try await Task.sleep(for: .milliseconds(250))
            guard try await playback.loadDocument().tracks.map(\.groupId) == original else {
                throw AudioPreferences.Error(message: "Timeline group preview changed project membership.")
            }
            let file = "timeline-group-gutter-\(name).png"
            try save(window, to: output.appending(path: file))
            print("SCREENSHOT \(file)")
        }
        stage(.finish)
        try await waitForGrouping(false)
    }

    @MainActor
    private func captureEditing(_ window: NSWindow, output: URL, playback: SoundDeskPlayback, beat: UUID) async throws {
        typealias Row = SoundDeskProject.Row.ID
        typealias Editing = SoundDeskWorkflowScenario.Editing
        typealias Workspace = SoundDeskWorkflowScenario.Workspace

        func awaitProject(_ stage: String, where matches: (SoundDeskProject) -> Bool) async throws -> SoundDeskProject {
            try await awaitEditedProject(stage, using: playback, where: matches)
        }

        func shot(_ name: String) throws {
            try save(window, to: output.appending(path: name))
            print("SCREENSHOT \(name)")
        }

        let initialClips = try await playback.loadDocument().tracks.flatMap(\.clips)
        let targets = Array(initialClips.prefix(2).map(\.id))
        guard targets.count == 2, targets.allSatisfy({ id in
            initialClips.contains { $0.id == id && $0.muted != true }
        }) else { throw CocoaError(.fileReadCorruptFile) }
        scenario = .init(workspace: .timeline, catalog: .effects, editing: .selectClips(targets))
        try await Task.sleep(for: .milliseconds(175))
        try shot("timeline-clip-power-before.png")
        for (context, muted, stage) in [(targets.first, true, "disabled"), (nil, false, "enabled")] {
            scenario?.editing = .clipPower(context: context)
            _ = try await awaitProject("\(stage) selected Timeline clips") { project in
                let states = Dictionary(uniqueKeysWithValues: project.tracks.flatMap(\.clips).map { ($0.id, $0.muted == true) })
                return initialClips.allSatisfy {
                    states[$0.id] == (targets.contains($0.id) ? muted : $0.muted == true)
                }
            }
            try shot("timeline-clip-power-\(stage).png")
        }

        for workspace in [Workspace.timeline, .mixer, .instrument] {
            func run(_ edit: Editing, _ stage: String, where matches: (SoundDeskProject) -> Bool) async throws -> SoundDeskProject {
                scenario = .init(workspace: workspace, catalog: .effects, editing: edit)
                return try await awaitProject("\(workspace.rawValue) \(stage)", where: matches)
            }
            let initial = try await playback.loadDocument()
            let existing = Set(initial.tracks.map(\.id))
            let topRows = initial.visibleRows(collapsed: [], in: initial.tracks)
                .filter { $0.depth == 0 && $0.id.subtrack == nil }
            guard topRows.count >= 2 else { throw CocoaError(.fileReadCorruptFile) }
            let keyboardStage = "\(workspace.rawValue) track keyboard navigation"
            let request = UUID()
            scenario = .init(workspace: workspace, catalog: .effects, showMixerEffectRows: workspace == .mixer,
                             trackKeyboard: .init(row: topRows[0].id, request: request))
            var header: CGRect?
            let deadline = ContinuousClock.now + .seconds(5)
            while ContinuousClock.now < deadline {
                if let target = display.workflowTrackHeader, target.request == request,
                   display.workflowTrackKeyboard.selection.isEmpty {
                    header = target.frame
                    break
                }
                try await Task.sleep(for: .milliseconds(25))
            }
            guard let header else {
                throw AudioPreferences.Error(message: "The \(keyboardStage) fixture did not reveal an unselected track header. "
                    + "Selection: \(display.workflowTrackKeyboard.selection). \(inputState(window))")
            }
            func awaitSelection(_ row: SoundDeskProject.Row, after action: String) async throws {
                let deadline = ContinuousClock.now + .seconds(5)
                while ContinuousClock.now < deadline {
                    let keyboard = display.workflowTrackKeyboard
                    if keyboard.selection == [row.id], keyboard.navigationOwner != nil,
                       NSEvent.pressedMouseButtons == 0 { return }
                    try await Task.sleep(for: .milliseconds(10))
                }
                let keyboard = display.workflowTrackKeyboard
                let selected = initial.visibleRows(collapsed: [], in: initial.tracks)
                    .filter { keyboard.selection.contains($0.id) }.map(\.name)
                throw AudioPreferences.Error(message: "Track keyboard workflow did not reach \(row.name) in \(workspace.rawValue) after \(action). "
                    + "Actual selection: \(selected). Navigation owner: \(String(describing: keyboard.navigationOwner)). "
                    + "Pressed mouse buttons: \(NSEvent.pressedMouseButtons). Track label frame: \(header). \(inputState(window))")
            }
            try await requireKeyWindow(window, for: keyboardStage)
            try clickWorkspace(at: CGPoint(x: header.midX, y: header.midY), in: window)
            try await awaitSelection(topRows[0], after: "clicking the track header")
            try shot("\(workspace.rawValue)-tracks-keyboard-before.png")
            for (forward, row) in [(true, topRows[1]), (false, topRows[0]), (true, topRows[1])] {
                let sent = ContinuousClock.now
                let inputCount = display.workflowTrackArrowCount
                try await sendArrow(to: window, forward: forward, stage: keyboardStage)
                try await awaitSelection(row, after: forward ? "Right Arrow" : "Left Arrow")
                guard display.workflowTrackArrowCount == inputCount + 1 else {
                    throw AudioPreferences.Error(message: "Expected one AppKit track header action in \(workspace.rawValue). "
                        + "Observed \(display.workflowTrackArrowCount - inputCount).")
                }
                print("TRACK KEYBOARD \(workspace.rawValue) \(sent.duration(to: .now))")
            }
            try shot("\(workspace.rawValue)-tracks-keyboard-after.png")
            let kind = workspace == .instrument ? "midi" : "audio"
            let added = try await run(.add(kind), "add \(kind)") {
                $0.tracks.contains { !existing.contains($0.id) && $0.kind == kind }
            }
            guard let track = added.tracks.first(where: { !existing.contains($0.id) }),
                  let first = initial.tracks.first else { throw CocoaError(.fileReadCorruptFile) }
            let row = Row(track: track.id)
            let title = "\(workspace.rawValue.capitalized) workflow"
            _ = try await run(.rename(row, title), "rename track") {
                $0.tracks.contains { $0.id == row.track && $0.name == title }
            }
            if workspace == .mixer {
                guard let second = initial.tracks.dropFirst().first else { throw CocoaError(.fileReadCorruptFile) }
                try await captureMixerTrackDrag(window, output: output, playback: playback, first: first.id, second: second.id)
                _ = try await awaitProject("reorder by dragging a Mixer strip") {
                    $0.tracks.prefix(2).map(\.id) == [second.id, first.id]
                }
                try shot("mixer-track-drag-after.png")
                print("EDITING PASS mixer-track-drag")
            } else {
                _ = try await run(.reorder(track.id, before: first.id), "reorder track") { $0.tracks.first?.id == track.id }
            }
            let grouped = try await run(.group([row, .init(track: first.id)]), "group tracks") { project in
                guard let group = project.tracks.first(where: { $0.id == row.track })?.groupId else { return false }
                return project.tracks.first(where: { $0.id == first.id })?.groupId == group
            }
            guard let group = grouped.tracks.first(where: { $0.id == row.track })?.groupId else {
                throw CocoaError(.fileReadCorruptFile)
            }
            try shot("\(workspace.rawValue)-tracks-grouped.png")
            _ = try await run(.ungroup(group), "ungroup tracks") { project in
                !project.tracks.contains { $0.id == group }
                    && project.tracks.contains { $0.id == track.id && $0.groupId == nil }
                    && project.tracks.contains { $0.id == first.id && $0.groupId == nil }
            }
            _ = try await run(.remove([row]), "delete track") { !$0.tracks.contains { $0.id == row.track } }
            print("EDITING PASS tracks-\(workspace.rawValue)")

            if workspace == .instrument { continue }
            let original = initial.tracks.first { $0.id == beat }?.beat?.subtracks.map(\.id) ?? []
            let withSubtrack = try await run(.addSubtrack(beat), "add Beat subtrack") {
                $0.tracks.first { $0.id == beat }?.beat?.subtracks.count == original.count + 1
            }
            guard let subtrack = withSubtrack.tracks.first(where: { $0.id == beat })?.beat?.subtracks
                .first(where: { !original.contains($0.id) }) else { throw CocoaError(.fileReadCorruptFile) }
            let subtrackRow = Row(track: beat, subtrack: subtrack.id)
            _ = try await run(.rename(subtrackRow, title), "rename Beat subtrack") {
                $0.tracks.first { $0.id == beat }?.beat?.subtracks.contains { $0.id == subtrack.id && $0.name == title } == true
            }
            _ = try await run(.reorderSubtrack(beat, subtrack.id, index: 0), "reorder Beat subtrack") {
                $0.tracks.first { $0.id == beat }?.beat?.subtracks.map(\.id) == [subtrack.id] + original
            }
            _ = try await run(.remove([subtrackRow]), "delete Beat subtrack") {
                $0.tracks.first { $0.id == beat }?.beat?.subtracks.map(\.id) == original
            }
        }
        print("EDITING PASS beat-subtracks")

        let initial = try await playback.loadDocument()
        for kind in ["midi", "beat"] {
            guard let track = initial.tracks.first(where: { $0.kind == kind }) else { throw CocoaError(.fileReadCorruptFile) }
            scenario = .init(workspace: .timeline, catalog: .sources, editing: .createPattern(track.id))
            _ = try await awaitProject("create \(kind) clip in Timeline") {
                $0.tracks.first { $0.id == track.id }?.clips.count == track.clips.count + 1
            }
            print("EDITING PASS create-\(kind)")
        }

        guard let track = initial.tracks.first(where: { $0.kind == "audio" && ($0.effects ?? []).isEmpty }),
              let asset = initial.assets.first(where: { $0.source != nil }),
              let midi = initial.tracks.first(where: { $0.kind == "midi" }),
              let layers = midi.instrument?.layers, let first = layers.first else {
            throw CocoaError(.fileReadCorruptFile)
        }
        let frame = (track.clips.map(\.endFrame).max() ?? 0) + UInt64(initial.sampleRateHz)
        func clips(_ project: SoundDeskProject) -> [SoundDeskProject.Clip] {
            project.tracks.first { $0.id == track.id }?.clips ?? []
        }
        func editClip(_ edit: TimelineClipPlacement, _ item: String,
                      where matches: (SoundDeskProject) -> Bool) async throws -> SoundDeskProject {
            scenario = .init(workspace: .timeline, catalog: .sources, editing: .placeClip(edit))
            let result = try await awaitProject(item, where: matches)
            print("EDITING PASS \(item)")
            return result
        }
        let placed = try await editClip(.init(tracks: [], clips: [], catalog: .init(kind: .sources,
            entries: [asset.id.uuidString.lowercased()], track: track.id, newTrack: nil, frame: frame)), "place-audio") {
                clips($0).contains { $0.startFrame == frame && $0.assetId == asset.id }
            }
        guard let clip = clips(placed).first(where: { $0.startFrame == frame }) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        let movedFrame = frame + UInt64(initial.sampleRateHz)
        let move = TimelineClipPlacement(tracks: [], clips: [
            .init(source: clip.id, id: clip.id, track: track.id, frame: movedFrame)
        ])
        for (phase, name) in [(TimelineClipReleaseStage.preview(move), "preview"), (.release, "pending")] {
            scenario = .init(workspace: .timeline, catalog: .sources, clipRelease: phase)
            try await Task.sleep(for: .milliseconds(250))
            try shot("timeline-clip-move-\(name).png")
        }
        scenario = .init(workspace: .timeline, catalog: .sources, clipRelease: .finish)
        _ = try await awaitProject("move-clip") {
            clips($0).contains { $0.id == clip.id && $0.startFrame == movedFrame && $0.lengthFrames == clip.lengthFrames }
        }
        try shot("timeline-clip-move-committed.png")
        print("EDITING PASS move-clip")
        let cut = max(1, clip.lengthFrames / 4)
        _ = try await editClip(.init(tracks: [], clips: [], edge: .init(kind: .trim, primary: clip.id, clips: [clip.id],
                                                                     left: false, delta: -Int64(cut))), "trim-clip") {
            clips($0).contains { $0.id == clip.id && $0.startFrame == movedFrame && $0.lengthFrames == clip.lengthFrames - cut }
        }
        _ = try await editClip(.init(tracks: [], clips: [], edge: .init(kind: .stretch, primary: clip.id, clips: [clip.id],
                                                                     left: false, delta: Int64(cut))), "stretch-clip") {
            clips($0).contains { $0.id == clip.id && $0.lengthFrames == clip.lengthFrames && $0.stretch != nil }
        }

        func layerIDs(_ project: SoundDeskProject) -> [UUID] {
            project.tracks.first { $0.id == midi.id }?.instrument?.layers?.map(\.id) ?? []
        }
        let originalLayers = layers.map(\.id)
        scenario = .init(workspace: .instrument, catalog: .components, editing: .instrument(midi.id, .init(operation: .addLayer)))
        let added = try await awaitProject("add instrument layer") { layerIDs($0).count == originalLayers.count + 1 }
        guard let layer = layerIDs(added).first(where: { !originalLayers.contains($0) }) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        scenario?.editing = .instrument(midi.id, .init(operation: .placeLayers, layers: [layer], before: first.id, duplicate: false))
        _ = try await awaitProject("reorder instrument layer") { layerIDs($0) == [layer] + originalLayers }
        scenario?.editing = .instrument(midi.id, .init(operation: .removeLayers, layers: [layer]))
        _ = try await awaitProject("delete instrument layer") { layerIDs($0) == originalLayers }
        print("EDITING PASS instrument-layers")

        func chain(_ project: SoundDeskProject) -> [SoundDeskProject.Effect] {
            project.tracks.first { $0.id == track.id }?.effects ?? []
        }
        scenario = .init(workspace: .timeline, catalog: .effects, editing: .select(.init(track: track.id), showEffects: true))
        try await Task.sleep(for: .milliseconds(300))
        try shot("effects-lane-before.png")
        scenario?.effects = .add("daw.eq3")
        _ = try await awaitProject("Effects Lane add 3-band EQ") { chain($0).map(\.unit.typeId) == ["daw.eq3"] }
        scenario?.effects = .add("daw.drive-v2")
        let installed = try await awaitProject("Effects Lane add Drive") {
            chain($0).map(\.unit.typeId) == ["daw.eq3", "daw.drive-v2"]
        }
        let effects = chain(installed)
        try shot("effects-lane-added.png")
        pageFrameEnabled = false
        try await Task.sleep(for: .milliseconds(300))
        try shot("effects-lane-frameless.png")
        pageFrameEnabled = true
        try await Task.sleep(for: .milliseconds(300))
        print("EDITING PASS effects-add")
        scenario?.effects = .reorder(effects[1].id, before: effects[0].id)
        _ = try await awaitProject("Effects Lane reorder") { chain($0).map(\.id) == [effects[1].id, effects[0].id] }
        try shot("effects-lane-reordered.png")
        let modulated = effects[1].id
        for request in [ModulationEdit(operation: .open, enabled: true), .init(operation: .add)] {
            scenario?.effects = .edit(.init(operation: .modulation, id: modulated, modulation: request))
            _ = try await awaitProject("set up modulation drag") { project in
                let state = chain(project).first { $0.id == modulated }?.unit.state
                return request.operation == .open ? state?["modulation_open"]?.flag == true
                    : state?["modulations"]?.array?.count == 1
            }
        }
        guard let firstRoute = await playback.effectModulation(modulated, on: track.id)?.routes.first else {
            throw CocoaError(.fileReadCorruptFile)
        }
        scenario?.effects = .edit(.init(operation: .modulation, id: modulated,
                                       modulation: .init(operation: .duplicate, id: firstRoute.id)))
        _ = try await awaitProject("add a neighboring modulation strip") { project in
            chain(project).first { $0.id == modulated }?.unit.state["modulations"]?.array?.count == 2
        }
        try await captureModulationCopy(window, output: output, playback: playback, track: track.id, effect: modulated)
        scenario?.effects = .select([effects[1].id])
        try await Task.sleep(for: .milliseconds(300))
        try shot("effects-keyboard-before.png")
        try await sendArrow(to: window, forward: true, stage: "Effects Lane keyboard navigation")
        try await Task.sleep(for: .milliseconds(300))
        scenario?.effects = .expectSelection(effects[0].id)
        try await Task.sleep(for: .milliseconds(300))
        try shot("effects-keyboard-after.png")
        let effectOrder = [effects[1].id, effects[0].id]
        try await selectUnits(effectOrder, in: window, stage: "Effects Lane Delete")
        try shot("effects-lane-selected.png")
        print("EDITING PASS effects-reorder")
        let clipsBeforeUnitDelete = try await playback.loadDocument().tracks.flatMap(\.clips).map(\.id)
        try await sendUnitDelete(to: window, forward: true, stage: "Effects Lane Delete")
        let afterUnitDelete = try await awaitProject("Effects Lane Delete removes both selected effects") { chain($0).isEmpty }
        guard afterUnitDelete.tracks.flatMap(\.clips).map(\.id) == clipsBeforeUnitDelete else {
            throw AudioPreferences.Error(message: "Effects Lane Delete also removed Timeline clips.")
        }
        try shot("effects-lane-deleted.png")
        print("EDITING PASS effects-delete")

        scenario?.effects = .add("daw.eq3")
        _ = try await awaitProject("add the first effect for Remove") { chain($0).count == 1 }
        scenario?.effects = .add("daw.drive-v2")
        let menuProject = try await awaitProject("add the second effect for Remove") { chain($0).count == 2 }
        let menuEffects = chain(menuProject).map(\.id)
        scenario?.effects = .select(menuEffects)
        try await Task.sleep(for: .milliseconds(175))
        scenario?.effects = .remove(menuEffects[0])
        _ = try await awaitProject("Effects Lane Remove removes both selected effects") { chain($0).isEmpty }
    }

    private func awaitEditedProject(_ stage: String, using playback: SoundDeskPlayback,
                                    where matches: (SoundDeskProject) -> Bool) async throws -> SoundDeskProject {
        let deadline = ContinuousClock.now + .seconds(8)
        while ContinuousClock.now < deadline {
            let project = try await playback.loadDocument()
            if matches(project) {
                // Allow the workspace to consume the worker reply and render the committed state.
                try await Task.sleep(for: .milliseconds(175))
                return project
            }
            try await Task.sleep(for: .milliseconds(30))
        }
        throw AudioPreferences.Error(message: "Editing workflow did not complete: \(stage).")
    }

    private func captureCatalogClicks(_ window: NSWindow, output: URL) async throws {
        let entry = "daw.eq3"
        let folder = "EQ"
        scenario = .init(workspace: .timeline, catalog: .effects)
        try await requireKeyWindow(window, for: "Effects catalog clicks")
        try await Task.sleep(for: .milliseconds(200))
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }

        func shot(_ stage: String) throws {
            let name = "catalog-click-\(stage).png"
            try save(window, to: output.appending(path: name))
            print("SCREENSHOT \(name)")
        }
        func entryMonitor(open: Bool) async throws -> CatalogDragInput.Monitor? {
            let deadline = ContinuousClock.now + .seconds(2)
            while ContinuousClock.now < deadline {
                let monitor = CatalogDragInput.Monitor.workflowSource(in: content, entry: entry, kind: .effects)
                if (monitor != nil) == open { return monitor }
                try await Task.sleep(for: .milliseconds(20))
            }
            throw AudioPreferences.Error(message: "The Effects catalog folder did not \(open ? "open" : "close").")
        }

        guard let label = CatalogFolderProbe.LabelView.find(folder, in: content) else {
            throw AudioPreferences.Error(message: "The EQ folder label is not visible.")
        }
        _ = try await entryMonitor(open: false)
        try shot("before")
        try clickWindow(at: label.convert(CGPoint(x: 35, y: label.bounds.midY), to: nil), in: window)
        guard label.isOpen?() == true else {
            throw AudioPreferences.Error(message: "The EQ label did not open its folder on mouse release.")
        }
        guard let monitor = try await entryMonitor(open: true), let row = monitor.rows[entry] else {
            throw CocoaError(.featureUnsupported)
        }
        let point = monitor.convert(CGPoint(x: row.midX, y: row.midY), to: nil)
        try clickWindow(at: point, in: window)
        guard monitor.workflowIsSelected?(entry) == true else {
            throw AudioPreferences.Error(message: "The first catalog click did not select the effect on release.")
        }
        try await Task.sleep(for: .milliseconds(80))
        try shot("after")

        guard let expanded = CatalogFolderProbe.LabelView.find(folder, in: content) else {
            throw CocoaError(.featureUnsupported)
        }
        try clickWindow(at: expanded.convert(CGPoint(x: -8, y: expanded.bounds.midY), to: nil), in: window)
        guard expanded.isOpen?() == false else {
            throw AudioPreferences.Error(message: "The EQ chevron did not close its folder on mouse release.")
        }
        _ = try await entryMonitor(open: false)
    }

    private func captureProviderDeletion(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                            recoveryRoot: recovery.appending(path: "provider-deletion"))
        _ = try await playback.loadDocument()
        try await addTrack("midi", using: playback)
        let fixture = try await playback.loadDocument()
        guard let track = fixture.tracks.first(where: { $0.kind == "midi" })?.id else {
            throw CocoaError(.fileReadCorruptFile)
        }
        self.project = fixture
        self.playback = playback
        fixtureID = "provider-deletion"
        try await Task.sleep(for: .milliseconds(250))

        func shot(_ name: String) throws {
            try save(window, to: output.appending(path: name))
            print("SCREENSHOT \(name)")
        }

        let providerCases: [(SoundDeskWorkflowScenario.UnitCase.Page, String, String, Bool)] = [
            (.lfos, "lfos", "daw.lfo", false), (.envelopes, "envelopes", "daw.envelope", true)
        ]
        for (page, field, entry, forward) in providerCases {
            func bus(_ project: SoundDeskProject) -> SoundDeskProject.Instrument.Bus? {
                let instrument = project.tracks.first { $0.id == track }?.instrument
                return page == .lfos ? instrument?.lfoLane : instrument?.envelopeLane
            }
            func installed(_ project: SoundDeskProject) -> [UUID] {
                bus(project)?.state[field]?.array?.compactMap { value in
                    guard let fields = value.object, fields["present"]?.flag != false else { return nil }
                    return fields["id"]?.choice.flatMap(UUID.init(uuidString:))
                } ?? []
            }
            let previous = try await playback.loadDocument()
            guard let owner = bus(previous)?.id else { throw CocoaError(.fileReadCorruptFile) }
            let existing = installed(previous)
            var next = previous
            for count in 1...2 {
                scenario = .init(workspace: .instrument, catalog: .components,
                                 editing: .installProvider(track, owner, entry, request: UUID()))
                next = try await awaitEditedProject("install \(field) unit \(count)", using: playback) {
                    installed($0).count == existing.count + count
                }
            }
            let ids = installed(next).filter { !existing.contains($0) }
            if page == .envelopes {
                let collapsed = ids.map { InstrumentEdit.Parameter(path: [$0.uuidString, "collapsed"], value: .flag(true)) }
                scenario?.editing = .instrument(track, .init(operation: .parameters, owner: owner,
                                                               path: [field], values: collapsed))
                _ = try await awaitEditedProject("collapse the two Envelopes for the compact viewport", using: playback) { project in
                    let units = bus(project)?.state[field]?.array ?? []
                    return ids.allSatisfy { id in
                        units.contains {
                            $0.object?["id"]?.choice.flatMap(UUID.init(uuidString:)) == id
                                && $0.object?["collapsed"]?.flag == true
                        }
                    }
                }
            }
            scenario = .init(workspace: .instrument, catalog: .components,
                             unitCase: .init(image: "", track: track, page: page, layer: nil))
            try await selectUnits(ids, in: window, stage: "\(field) Delete")
            try shot("\(field)-delete-before.png")
            try await sendUnitDelete(to: window, forward: forward, stage: "\(field) Delete")
            _ = try await awaitEditedProject("Delete removes both selected \(field)", using: playback) { installed($0) == existing }
            try shot("\(field)-delete-after.png")
        }
    }

    private func selectUnits(_ ids: [UUID], in window: NSWindow, stage: String) async throws {
        var matchingMonitor = "none"
        func locations(in view: NSView) -> [CGPoint]? {
            if let monitor = view as? EffectStripDragInput.Monitor,
               let handle = monitor.dragHandle, ids.allSatisfy(monitor.strips.contains) {
                matchingMonitor = "enabled \(monitor.enabled), visible \(monitor.visibleRect), starts \(monitor.layout.starts)"
                guard monitor.enabled else { return nil }
                let points = ids.compactMap { id in
                    monitor.strips.firstIndex(of: id).flatMap { index -> CGPoint? in
                        guard monitor.layout.starts.indices.contains(index) else { return nil }
                        let point = CGPoint(x: monitor.layout.starts[index] + handle.midX, y: handle.midY)
                        return monitor.visibleRect.contains(point) ? monitor.convert(point, to: nil) : nil
                    }
                }
                if points.count == ids.count { return points }
            }
            return view.subviews.lazy.compactMap { locations(in: $0) }.first
        }
        try await requireKeyWindow(window, for: stage)
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline {
            if let content = window.contentView, let points = locations(in: content) {
                for (index, point) in points.enumerated() {
                    try clickWindow(at: point, in: window, modifiers: index == 0 ? [] : .shift)
                    try await Task.sleep(for: .milliseconds(100))
                }
                return
            }
            try await Task.sleep(for: .milliseconds(30))
        }
        throw AudioPreferences.Error(message: "\(stage): no visible selection endpoints. Matching monitor: \(matchingMonitor).")
    }

    private func sendUnitDelete(to window: NSWindow, forward: Bool, stage: String) async throws {
        try await requireKeyWindow(window, for: stage)
        let character = forward ? "\u{f728}" : "\u{7f}"
        for type: NSEvent.EventType in [.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: type, location: .zero,
                modifierFlags: forward ? [.function, .numericPad] : [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                characters: character, charactersIgnoringModifiers: character, isARepeat: false,
                keyCode: forward ? 117 : 51) else { throw CocoaError(.featureUnsupported) }
            NSApp.sendEvent(event)
        }
    }

    private func captureModulationCopy(_ window: NSWindow, output: URL, playback: SoundDeskPlayback,
                                       track: UUID, effect: UUID) async throws {
        func routes() async -> [ParameterModulation.Route] {
            await playback.effectModulation(effect, on: track)?.routes ?? []
        }
        let original = await routes()
        let ids = original.map(\.id)
        guard original.count == 2, let route = original.first else { throw CocoaError(.fileReadCorruptFile) }
        func findMonitor(_ view: NSView) -> EffectStripDragInput.Monitor? {
            if let monitor = view as? EffectStripDragInput.Monitor, monitor.enabled,
               monitor.allowsCopy, monitor.strips == ids { return monitor }
            return view.subviews.lazy.compactMap { findMonitor($0) }.first
        }
        try await requireKeyWindow(window, for: "modulation drag copy")
        guard let content = window.contentView, let monitor = findMonitor(content) else {
            throw AudioPreferences.Error(message: "Modulation copy: the route drag monitor is unavailable.")
        }
        let source = CGPoint(x: 4, y: monitor.bounds.midY)
        let end = CGPoint(x: monitor.layout.insertionOffset(at: ids.count) + monitor.layout.gap + 4, y: source.y)
        let between = CGPoint(x: source.x + monitor.layout.starts[1], y: source.y)
        let middle = CGPoint(x: monitor.layout.widths[0] * 0.35, y: source.y)
        guard monitor.visibleRect.contains(source), monitor.visibleRect.contains(end),
              monitor.visibleRect.contains(middle) else {
            throw AudioPreferences.Error(message: "Modulation copy: both drag endpoints must be visible.")
        }
        func send(_ type: NSEvent.EventType, at point: CGPoint, modifiers: NSEvent.ModifierFlags) throws {
            guard let event = NSEvent.mouseEvent(with: type, location: monitor.convert(point, to: nil),
                modifierFlags: modifiers, timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1,
                pressure: type == .leftMouseUp ? 0 : 1) else { throw CocoaError(.featureUnsupported) }
            monitor.receiveWorkflowEvent(event)
        }
        func shot(_ stage: String) throws {
            let file = "modulation-copy-\(stage).png"
            try save(window, to: output.appending(path: file))
            print("SCREENSHOT \(file)")
        }
        guard let frame = content.superview ?? window.contentView else { throw CocoaError(.fileReadCorruptFile) }
        // The Source heading in the ghost must stay at the same x as in the move capture.
        let headingColumns = (15...85).map { column in
            middle.x - source.x + monitor.layout.widths[0] * CGFloat(column) / 100
        }
        func headingCenter(_ stage: String) throws -> CGFloat {
            let file = output.appending(path: "modulation-copy-\(stage).png")
            guard let image = NSBitmapImageRep(data: try Data(contentsOf: file)) else {
                throw CocoaError(.fileReadCorruptFile)
            }
            let bounds = frame.bounds
            var sum: CGFloat = 0
            var count: CGFloat = 0
            for column in headingColumns {
                for percent in 4...9 {
                    let position = CGPoint(x: column, y: monitor.bounds.height * CGFloat(percent) / 100)
                    let point = frame.convert(monitor.convert(position, to: nil), from: nil)
                    let x = Int((point.x - bounds.minX) / bounds.width * CGFloat(image.pixelsWide))
                    let y = frame.isFlipped ? point.y - bounds.minY : bounds.maxY - point.y
                    let row = Int(y / bounds.height * CGFloat(image.pixelsHigh))
                    if let color = image.colorAt(x: x, y: row)?.usingColorSpace(.deviceRGB),
                       color.redComponent > 0.32 {
                        sum += column
                        count += 1
                    }
                }
            }
            guard count > 0 else {
                throw AudioPreferences.Error(message: "Modulation copy: the Source heading is missing from the drag position.")
            }
            return sum / count
        }
        try shot("before")
        try send(.leftMouseDown, at: source, modifiers: [])
        try send(.leftMouseDragged, at: end, modifiers: .option)
        try send(.leftMouseUp, at: end, modifiers: [])
        try send(.leftMouseDown, at: source, modifiers: [])
        try send(.leftMouseDragged, at: middle, modifiers: [])
        try await Task.sleep(for: .milliseconds(175))
        try shot("move-preview")
        try send(.leftMouseDragged, at: middle, modifiers: .option)
        guard monitor.dragging, await routes().map(\.id) == ids else {
            throw AudioPreferences.Error(message: "Modulation copy: the drag must preview before editing the project.")
        }
        try await Task.sleep(for: .milliseconds(175))
        try shot("preview")
        guard try abs(headingCenter("move-preview") - headingCenter("preview")) <= 3 else {
            throw AudioPreferences.Error(message: "Modulation copy: Option shifted the ghost away from the pointer grip.")
        }
        try send(.leftMouseDragged, at: end, modifiers: .option)
        try await Task.sleep(for: .milliseconds(175))
        try shot("end-preview")
        try send(.leftMouseDragged, at: between, modifiers: .option)
        try send(.leftMouseUp, at: between, modifiers: .option)
        let deadline = ContinuousClock.now + .seconds(8)
        while ContinuousClock.now < deadline {
            let saved = await routes()
            if saved.count == 3, saved[0].id == route.id, saved[2].id == original[1].id, !ids.contains(saved[1].id),
               saved[1].destination == route.destination, saved[1].source == route.source,
               saved[1].sidechain == route.sidechain, saved[1].amount == route.amount, saved[1].enabled == route.enabled {
                try await Task.sleep(for: .milliseconds(175))
                try shot("after")
                return
            }
            try await Task.sleep(for: .milliseconds(30))
        }
        throw AudioPreferences.Error(message: "Modulation copy: release must insert one matching route in the preview gap.")
    }

    private func checkMIDINoteDeletion(_ window: NSWindow, playback: SoundDeskPlayback, clip: UUID) async throws {
        func noteIDs() async throws -> Set<UUID> {
            let project = try await playback.loadDocument()
            guard let midiClip = project.tracks.flatMap(\.clips).first(where: { $0.id == clip }),
                  let pattern = project.assets.first(where: { $0.id == midiClip.assetId })?.midiPattern else {
                throw AudioPreferences.Error(message: "MIDI note Delete removed the clip or its pattern.")
            }
            return Set(pattern.notes.map(\.id))
        }

        var remaining = try await noteIDs()
        guard remaining.count >= 4 else { throw CocoaError(.fileReadCorruptFile) }
        scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip)
        try await Task.sleep(for: .milliseconds(350))
        let keys: [(UInt16, String, NSEvent.ModifierFlags, Int)] = [
            (117, "\u{f728}", [.function, .numericPad], 2), (51, "\u{7f}", [], 1)
        ]
        for (code, character, modifiers, count) in keys {
            let selected = Set(remaining.prefix(count))
            scenario?.midiNoteDeletionSelection = selected
            try await Task.sleep(for: .milliseconds(250))
            try await requireKeyWindow(window, for: "MIDI note deletion")
            guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers,
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                characters: character, charactersIgnoringModifiers: character, isARepeat: false, keyCode: code) else {
                throw CocoaError(.featureUnsupported)
            }
            NSApp.sendEvent(event)
            remaining.subtract(selected)
            let deadline = ContinuousClock.now + .seconds(3)
            while try await noteIDs() != remaining {
                guard ContinuousClock.now < deadline else {
                    throw AudioPreferences.Error(message: "Key code \(code) did not remove only the selected MIDI notes.")
                }
                try await Task.sleep(for: .milliseconds(25))
            }
        }
        print("MIDI note Delete and Backspace passed.")
    }

    private func requireKeyWindow(_ window: NSWindow, for stage: String) async throws {
        if !NSApp.isActive {
            // Reopen this instance if another app took focus during a capture.
            let activation = NSWorkspace.OpenConfiguration()
            activation.allowsRunningApplicationSubstitution = false
            activation.promptsUserIfNeeded = false
            NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: activation, completionHandler: nil)
        }
        if !window.isKeyWindow { window.makeKeyAndOrderFront(nil) }
        let deadline = ContinuousClock.now + .seconds(5)
        while !(NSApp.isActive && window.isKeyWindow) && ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
        guard NSApp.isActive, window.isKeyWindow else {
            throw AudioPreferences.Error(message: "The workflow window could not receive keyboard events for \(stage). "
                + inputState(window))
        }
    }

    private func inputState(_ window: NSWindow) -> String {
        let frontmost = NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "none"
        return "Frontmost app: \(frontmost). App active: \(NSApp.isActive). Key window: \(window.isKeyWindow). "
            + "Window visible: \(window.isVisible). Can become key: \(window.canBecomeKey). "
            + "First responder: \(String(describing: window.firstResponder))."
    }

    private func clickWorkspace(at point: CGPoint, in window: NSWindow) throws {
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        let y = content.isFlipped ? point.y : content.bounds.height - point.y
        let location = content.convert(CGPoint(x: point.x, y: y), to: nil)
        try clickWindow(at: location, in: window)
    }

    private func clickWindow(at location: CGPoint, in window: NSWindow, modifiers: NSEvent.ModifierFlags = []) throws {
        for type: NSEvent.EventType in [.leftMouseDown, .leftMouseUp] {
            guard let event = NSEvent.mouseEvent(with: type, location: location, modifierFlags: modifiers,
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                eventNumber: 0, clickCount: 1, pressure: type == .leftMouseDown ? 1 : 0) else {
                throw CocoaError(.featureUnsupported)
            }
            NSApp.sendEvent(event)
        }
    }

    private func sendArrow(to window: NSWindow, forward: Bool, stage: String) async throws {
        try await requireKeyWindow(window, for: stage)
        let arrow = String(UnicodeScalar(forward ? NSRightArrowFunctionKey : NSLeftArrowFunctionKey)!)
        for type: NSEvent.EventType in [.keyDown, .keyUp] {
            guard let key = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [.numericPad, .function],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                characters: arrow, charactersIgnoringModifiers: arrow, isARepeat: false, keyCode: forward ? 124 : 123) else {
                throw CocoaError(.featureUnsupported)
            }
            NSApp.sendEvent(key)
        }
    }

    @MainActor
    private func captureMixerTrackDrag(_ window: NSWindow, output: URL, playback: SoundDeskPlayback,
                                       first: UUID, second: UUID) async throws {
        try await captureMixerDrag(window, output: output, name: "mixer-track-drag", axis: .horizontal,
                                   ids: [first, second]) {
            try await playback.loadDocument().tracks.map(\.id)
        }
    }

    @MainActor
    private func captureMixerDrag(_ window: NSWindow, output: URL, name: String, axis: Axis,
                                  ids: [UUID], readOrder: () async throws -> [UUID]) async throws {
        func sourceMonitor(in view: NSView) -> EffectStripDragInput.Monitor? {
            if let monitor = view as? EffectStripDragInput.Monitor, monitor.enabled, monitor.axis == axis,
               monitor.strips.prefix(2).elementsEqual(ids) { return monitor }
            return view.subviews.lazy.compactMap { sourceMonitor(in: $0) }.first
        }
        func endpoints(in monitor: EffectStripDragInput.Monitor) -> (source: CGPoint, target: CGPoint) {
            let origin = monitor.layout.starts[1] + monitor.layout.widths[1] / 2
            let target = monitor.layout.starts[0] + monitor.layout.widths[0] / 4
            if axis == .horizontal {
                return (CGPoint(x: origin, y: MixerHeader.height / 2), CGPoint(x: target, y: MixerHeader.height / 2))
            }
            return (CGPoint(x: monitor.bounds.midX, y: origin), CGPoint(x: monitor.bounds.midX, y: target))
        }

        func waitForVisibleEndpoints() async throws -> (EffectStripDragInput.Monitor, CGPoint, CGPoint) {
            var detail = "could not find the Mixer source drag monitor"
            let deadline = ContinuousClock.now + .seconds(5)
            while ContinuousClock.now < deadline {
                if let content = window.contentView, let monitor = sourceMonitor(in: content) {
                    let points = endpoints(in: monitor)
                    let visible = monitor.visibleRect
                    if visible.contains(points.source), visible.contains(points.target) {
                        return (monitor, points.source, points.target)
                    }
                    detail = "drag endpoints are outside the visible Mixer region "
                        + "(source \(points.source), target \(points.target), visible \(visible), window \(content.bounds.size))"
                }
                try await Task.sleep(for: .milliseconds(25))
            }
            throw AudioPreferences.Error(message: "\(name): \(detail).")
        }

        let original = try await readOrder()

        func event(_ type: NSEvent.EventType, at point: CGPoint, to monitor: EffectStripDragInput.Monitor) throws {
            guard let input = NSEvent.mouseEvent(with: type, location: point, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else {
                throw CocoaError(.featureUnsupported)
            }
            monitor.receiveWorkflowEvent(input)
        }
        for cancel in [true, false] {
            let (monitor, sourcePoint, targetPoint) = try await waitForVisibleEndpoints()
            if cancel {
                print("MIXER DRAG \(name) source \(sourcePoint), target \(targetPoint), visible \(monitor.visibleRect), window \(window.contentView?.bounds.size ?? .zero)")
                try save(window, to: output.appending(path: "\(name)-before.png"))
                print("SCREENSHOT \(name)-before.png")
            }
            let start = monitor.convert(sourcePoint, to: nil)
            let end = monitor.convert(targetPoint, to: nil)
            try event(.leftMouseDown, at: start, to: monitor)
            try event(.leftMouseDragged, at: end, to: monitor)
            guard monitor.dragging else {
                throw AudioPreferences.Error(message: "\(name): the monitor did not start a drag preview.")
            }
            guard try await readOrder() == original else {
                throw AudioPreferences.Error(message: "\(name): the saved order changed before release.")
            }
            if cancel {
                guard let escape = NSEvent.keyEvent(with: .keyDown, location: end, modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                    context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false,
                    keyCode: 53) else { throw CocoaError(.featureUnsupported) }
                monitor.receiveWorkflowEvent(escape)
            } else {
                try await Task.sleep(for: .milliseconds(175))
                try save(window, to: output.appending(path: "\(name)-preview.png"))
                print("SCREENSHOT \(name)-preview.png")
            }
            try event(.leftMouseUp, at: end, to: monitor)
            if cancel {
                guard !monitor.dragging, try await readOrder() == original else {
                    throw AudioPreferences.Error(message: "Escape must cancel the Mixer drag.")
                }
            }
        }
    }

    @MainActor
    private func captureSubtrackRename(_ window: NSWindow, output: URL, playback: SoundDeskPlayback,
                                       track: UUID, clip: UUID) async throws {
        func name() async throws -> String? {
            try await playback.loadDocument().tracks.first { $0.id == track }?.beat?.subtracks.first?.name
        }
        let original = try await name()
        scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip)
        try await Task.sleep(for: .milliseconds(300))
        try save(window, to: output.appending(path: "subtrack-rename-before.png"))
        print("SCREENSHOT subtrack-rename-before.png")

        for (location, stage, expected) in [
            (TrackNameEdit.Location.trackHeader, "timeline", "Timeline renamed"),
            (.beatEditor, "beat-editor", "Beat editor renamed")
        ] {
            try await requireKeyWindow(window, for: "\(stage) subtrack rename")
            scenario?.trackRenameLocation = location
            let (field, editor, delegate) = try await awaitSubtrackNameField(in: window, stage: stage)
            let image = "subtrack-rename-\(stage).png"
            try save(window, to: output.appending(path: image))
            print("SCREENSHOT \(image)")
            editor.string = expected
            guard delegate.control(field, textView: editor, doCommandBy: #selector(NSResponder.insertNewline(_:))) else {
                throw CocoaError(.fileWriteUnknown)
            }
            var updated: String?
            for _ in 0..<100 {
                updated = try await name()
                if updated == expected { break }
                try await Task.sleep(for: .milliseconds(25))
            }
            guard updated == expected, updated != original else {
                throw AudioPreferences.Error(message: "Subtrack rename did not commit in \(stage).")
            }
            scenario?.trackRenameLocation = nil
            try await Task.sleep(for: .milliseconds(200))
        }
    }

    private func awaitSubtrackNameField(in window: NSWindow, stage: String) async throws
        -> (InlineNameField.NameField, NSTextView, InlineNameField.Coordinator) {
        let deadline = ContinuousClock.now + .seconds(5)
        var fields: [InlineNameField.NameField] = []
        repeat {
            fields = window.contentView.map { subtrackNameFields(in: $0) } ?? []
            if window.isKeyWindow, fields.count == 1, let field = fields.first,
               let editor = field.currentEditor() as? NSTextView, window.firstResponder === editor,
               let delegate = field.delegate as? InlineNameField.Coordinator {
                return (field, editor, delegate)
            }
            try await Task.sleep(for: .milliseconds(25))
        } while ContinuousClock.now < deadline
        throw AudioPreferences.Error(message: "Subtrack rename in \(stage) did not focus one field. "
            + "Visible fields: \(fields.count). Key window: \(window.isKeyWindow). "
            + "Field editor present: \(fields.first?.currentEditor() != nil). "
            + "First responder: \(String(describing: window.firstResponder)).")
    }

    private func subtrackNameFields(in view: NSView) -> [InlineNameField.NameField] {
        let own = (view as? InlineNameField.NameField).flatMap { field in
            field.accessibilityLabel() == "Subtrack name" && !field.isHiddenOrHasHiddenAncestor ? field : nil
        }
        return (own.map { [$0] } ?? []) + view.subviews.flatMap { subtrackNameFields(in: $0) }
    }

    @MainActor
    private func captureMixerStack(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        let originalSize = content.frame.size
        window.setContentSize(NSSize(width: 1024, height: 677))
        defer { window.setContentSize(originalSize) }
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                            recoveryRoot: recovery.appending(path: "mixer-effect-stack"))
        let project = try await playback.loadDocument()
        guard let track = project.tracks.first,
              playback.changeTiming(.catalogUnits(.init(kind: .effects, entries: ["daw.drive-v2", "daw.compressor"],
                                                        track: track.id))) else {
            throw AudioPreferences.Error(message: "Could not add the Mixer effect fixtures.")
        }
        var installed: SoundDeskProject?
        for _ in 0..<400 {
            if let reply = await playback.takeTimingEdit() {
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                installed = reply.project
                break
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        guard let installed, installed.tracks.first?.effects?.count == 2 else {
            throw AudioPreferences.Error(message: "The Mixer fixture needs two effects on its first strip.")
        }
        guard playback.editTracks(.init(operation: .send, trackId: track.id, send: .init(operation: .add))) else {
            throw AudioPreferences.Error(message: "Could not add the Mixer send fixture.")
        }
        for _ in 0..<400 {
            if let reply = playback.takeTrackMove() {
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                let routed = try await playback.loadDocument()
                guard routed.tracks.first?.sends?.count == 1 else { break }
                self.project = routed
                self.playback = playback
                fixtureID = "mixer-effect-stack"
                scenario = .init(workspace: .mixer, catalog: .sources,
                                 mixerFaderHeight: 48,
                                 showMixerEffectRows: true,
                                 showMixerEffectsLane: false)
                func order() async throws -> [UUID] {
                    try await playback.loadDocument().tracks.first { $0.id == track.id }?.effects?.map(\.id) ?? []
                }
                let original = try await order()
                try await captureMixerDrag(window, output: output, name: "mixer-effect-drag",
                                           axis: .vertical, ids: original, readOrder: order)
                try FileManager.default.copyItem(at: output.appending(path: "mixer-effect-drag-before.png"),
                                                 to: output.appending(path: "mixer-effect-stack.png"))
                print("SCREENSHOT mixer-effect-stack.png")
                for _ in 0..<200 {
                    if try await order() == Array(original.reversed()), display.workflowCanEditTracks {
                        scenario = .init(workspace: .mixer, catalog: .sources, mixerFaderHeight: 48,
                                         showMixerEffectRows: true, editing: .select(.init(track: track.id)))
                        try await Task.sleep(for: .milliseconds(300))
                        try save(window, to: output.appending(path: "mixer-effect-drag-after.png"))
                        print("SCREENSHOT mixer-effect-drag-after.png")
                        print("EDITING PASS mixer-effect-drag")
                        return
                    }
                    try await Task.sleep(for: .milliseconds(25))
                }
                throw AudioPreferences.Error(message: "The Mixer did not commit and publish the reversed effect order.")
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        throw AudioPreferences.Error(message: "Timed out installing the Mixer send fixture.")
    }

    @MainActor
    private func captureMixerStackOverflow(_ window: NSWindow, output: URL, manifest: URL,
                                           recovery: URL) async throws {
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        let originalSize = content.frame.size
        defer { window.setContentSize(originalSize) }
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                             recoveryRoot: recovery.appending(path: "mixer-stack-overflow"))
        let initial = try await playback.loadDocument()
        guard let original = initial.tracks.first else { throw CocoaError(.fileReadCorruptFile) }
        let track = original.id
        let entries = Array(repeating: "daw.compressor", count: 14)
        guard playback.changeTiming(.catalogUnits(.init(kind: .effects, entries: entries, track: track))) else {
            throw AudioPreferences.Error(message: "Could not add the overflow effects.")
        }
        var ready = false
        for _ in 0..<400 {
            if let reply = await playback.takeTimingEdit() {
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                ready = true
                break
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        guard ready else { throw AudioPreferences.Error(message: "Timed out adding the overflow effects.") }
        for _ in 0..<10 {
            try await editTrack(.init(operation: .send, trackId: track, send: .init(operation: .add)), using: playback)
        }
        let project = try await playback.loadDocument()
        guard let source = project.tracks.first(where: { $0.id == track }),
              source.effects?.count == (original.effects?.count ?? 0) + entries.count,
              source.sends?.count == (original.sends?.count ?? 0) + 10 else {
            throw AudioPreferences.Error(message: "The Mixer overflow fixture needs populated effects and sends.")
        }
        self.project = project
        fixtureID = "mixer-stack-overflow"
        scenario = .init(workspace: .mixer, catalog: .sources, showMixerEffectRows: true)
        window.setContentSize(NSSize(width: 1200, height: 800))
        func overflow(in view: NSView) -> [NSScrollView] {
            let children = view.subviews.flatMap { overflow(in: $0) }
            guard let scroll = view as? NSScrollView,
                  scroll.hasVerticalScroller, scroll.bounds.width < MixerStripMetrics.stripWidth + 1,
                  let document = scroll.documentView,
                  document.bounds.height > scroll.documentVisibleRect.height + 1 else { return children }
            return [scroll] + children
        }
        func waitForStacks(_ stage: String) async throws -> [NSScrollView] {
            let deadline = ContinuousClock.now + .seconds(5)
            while true {
                content.layoutSubtreeIfNeeded()
                let stacks = overflow(in: content)
                if stacks.count == 2, stacks.allSatisfy({ $0.scrollerStyle == .overlay && $0.autohidesScrollers }) {
                    return stacks.sorted { $0.convert($0.bounds, to: nil).midY > $1.convert($1.bounds, to: nil).midY }
                }
                if ContinuousClock.now >= deadline {
                    throw AudioPreferences.Error(message: "Expected two auto-hiding overlay Mixer stacks \(stage). "
                        + "Found \(stacks.count) with styles \(stacks.map { $0.scrollerStyle.rawValue }).")
                }
                try await Task.sleep(for: .milliseconds(25))
            }
        }
        let mountedStacks = try await waitForStacks("after layout")
        // AppKit reapplies the system scrollbar style when its input settings change.
        mountedStacks.forEach { $0.scrollerStyle = .legacy }
        let stacks = try await waitForStacks("after restoring the legacy style")
        let stackFrames = stacks.map { $0.convert($0.bounds, to: nil) }
        let dividerGap = stackFrames[0].minY - stackFrames[1].maxY
        guard abs(dividerGap - (MixerStripMetrics.sectionPadding + 1)) <= 1 else {
            throw AudioPreferences.Error(message: "The Effects stack stops \(dividerGap) points above the Sends viewport.")
        }
        func enclosingScrollViews(of view: NSView) -> [NSScrollView] {
            var ancestor = view.superview
            var result: [NSScrollView] = []
            while let current = ancestor {
                if let scroll = current as? NSScrollView { result.append(scroll) }
                ancestor = current.superview
            }
            return result
        }
        let idle = "mixer-stack-overflow-idle.png"
        try await requireKeyWindow(window, for: "Mixer stack scrollbar hover")
        try await Task.sleep(for: OverlayScrollers.hideDelay)
        try save(window, to: output.appending(path: idle))
        print("SCREENSHOT \(idle)")
        func hoverProbe(in view: NSView, for stack: NSScrollView) -> OverlayScrollers.Attachment? {
            if let probe = view as? OverlayScrollers.Attachment,
               probe.hoverEntireViewport, probe.enclosingScrollView === stack { return probe }
            return view.subviews.lazy.compactMap { hoverProbe(in: $0, for: stack) }.first
        }
        for (name, stack) in zip(["effects", "sends"], stacks) {
            let center = CGPoint(x: stack.visibleRect.midX, y: stack.visibleRect.midY)
            guard let probe = hoverProbe(in: stack, for: stack),
                  let event = NSEvent.mouseEvent(with: .mouseMoved,
                    location: stack.convert(center, to: nil), modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                    context: nil, eventNumber: 0, clickCount: 0, pressure: 0) else {
                throw AudioPreferences.Error(message: "The \(name) stack needs its own hover overlay.")
            }
            probe.mouseMoved(with: event)
            try await Task.sleep(for: .milliseconds(120))
            let hovered = "mixer-stack-overflow-\(name)-hover.png"
            try save(window, to: output.appending(path: hovered))
            print("SCREENSHOT \(hovered)")
            probe.mouseExited(with: event)
            try await Task.sleep(for: OverlayScrollers.hideDelay)
        }
        for (index, stack) in stacks.enumerated() {
            let enclosing = enclosingScrollViews(of: stack)
            let enclosingOffsets = enclosing.map { $0.contentView.bounds.origin }
            let clip = stack.contentView
            let top = clip.bounds.origin
            let other = stacks[1 - index].contentView
            let otherOrigin = other.bounds.origin
            guard let document = stack.documentView else { throw CocoaError(.featureUnsupported) }
            let bottom = document.bounds.maxY - stack.documentVisibleRect.height
            clip.scroll(to: CGPoint(x: top.x, y: bottom))
            stack.reflectScrolledClipView(clip)
            guard clip.bounds.origin != top, !enclosing.isEmpty,
                  enclosing.map({ $0.contentView.bounds.origin }) == enclosingOffsets,
                  other.bounds.origin == otherOrigin else {
                throw AudioPreferences.Error(message: "Scrolling a Mixer stack moved another viewport or did not scroll.")
            }
        }
        stacks.forEach { $0.flashScrollers() }
        let scrolled = "mixer-stack-overflow-scrolled.png"
        try save(window, to: output.appending(path: scrolled))
        print("SCREENSHOT \(scrolled)")
    }

    @MainActor
    private func captureSamplerDrop(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        // Set up this project before attaching a SoundDeskWorkspace, which polls edit replies.
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                            recoveryRoot: recovery.appending(path: "sampler-clip-drop"))
        _ = try await playback.loadDocument()
        try await addTrack("midi", using: playback)
        let project = try await playback.loadDocument()
        guard let clip = project.tracks.first?.clips.first,
              let track = project.tracks.first(where: { $0.kind == "midi" }),
              let layer = track.instrument?.layers?.first,
              playback.changeTiming(.catalogUnits(.init(kind: .components, entries: ["daw.sampler"],
                                                        track: track.id, owner: layer.id))) else {
            throw AudioPreferences.Error(message: "Could not install the Sampler clip-drop fixture.")
        }
        let installDeadline = ContinuousClock.now + .seconds(10)
        var installed: SoundDeskProject?
        while ContinuousClock.now < installDeadline {
            if let reply = await playback.takeTimingEdit() {
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                installed = reply.project
                break
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        guard let installed else {
            throw AudioPreferences.Error(message: "Timed out installing the Sampler clip-drop fixture.")
        }
        self.project = installed
        self.playback = playback
        fixtureID = "sampler-clip-drop"
        scenario = .init(workspace: .timeline, catalog: .effects)
        try await Task.sleep(for: .milliseconds(250))
        try saveSamplerDrop("before", window: window, output: output)
        scenario?.samplerClipAction = .moveInTimeline(clip.id)
        try await Task.sleep(for: .milliseconds(250))
        try saveSamplerDrop("timeline-move", window: window, output: output)
        scenario?.samplerClipAction = .begin
        try await Task.sleep(for: .milliseconds(250))
        scenario?.samplerClipAction = .hover
        try await Task.sleep(for: .milliseconds(250))
        try saveSamplerDrop("hover", window: window, output: output)
        scenario?.samplerClipAction = .release
        let dropDeadline = ContinuousClock.now + .seconds(10)
        while samplerDropReply == nil, ContinuousClock.now < dropDeadline {
            if let samplerDropError { throw AudioPreferences.Error(message: samplerDropError) }
            try await Task.sleep(for: .milliseconds(25))
        }
        guard let updated = samplerDropReply?.project,
              updated.tracks.first?.clips == project.tracks.first?.clips,
              let sampler = updated.tracks.first(where: { $0.id == track.id })?.instrument?.layers?.first?.state["sampler"]?.object,
              sampler["input"]?.object?["asset_id"]?.choice.flatMap(UUID.init(uuidString:)) == clip.assetId else {
            throw AudioPreferences.Error(message: "The clip drop did not assign the Sampler source.")
        }
        self.project = updated
        fixtureID = "sampler-clip-dropped"
        scenario = .init(workspace: .instrument, catalog: .components,
                         unitCase: .init(image: "sampler-clip-after.png", track: track.id, page: .layer, layer: layer.id))
        try await Task.sleep(for: .milliseconds(250))
        try saveSamplerDrop("after", window: window, output: output)
    }

    @MainActor
    private func saveSamplerDrop(_ state: String, window: NSWindow, output: URL) throws {
        let name = "sampler-clip-\(state).png"
        try save(window, to: output.appending(path: name))
        print("SCREENSHOT \(name)")
    }

    private struct UnitFixture: Decodable {
        let unit: String
        let cases: [SoundDeskWorkflowScenario.UnitCase]
    }

    @MainActor
    private func captureUnits(_ window: NSWindow, output: URL, recovery: URL) async throws {
        guard let path = ProcessInfo.processInfo.environment["DAW_WORKFLOW_UNIT_FIXTURES"] else {
            throw CocoaError(.fileNoSuchFile)
        }
        let root = URL(filePath: path, directoryHint: .isDirectory)
        let fixtures = try JSONDecoder().decode([UnitFixture].self, from: Data(contentsOf: root.appending(path: "index.json")))
        for fixture in fixtures {
            logStage("Capture \(fixture.unit)")
            let manifest = root.appending(path: fixture.unit).appending(path: "project.json")
            let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
            let project = try await playback.loadDocument()
            self.project = project
            self.playback = playback
            fixtureID = fixture.unit
            for unitCase in fixture.cases {
                guard project.tracks.contains(where: { $0.id == unitCase.track }) else {
                    throw AudioPreferences.Error(message: "Missing unit fixture track for \(unitCase.image)")
                }
                let workspace: SoundDeskWorkflowScenario.Workspace = unitCase.page == .effects ? .timeline : .instrument
                scenario = .init(workspace: workspace, catalog: workspace == .timeline ? .effects : .components,
                                 unitCase: unitCase)
                // Allow the production track selection and instrument page to settle.
                try await Task.sleep(for: .milliseconds(250))
                let url = output.appending(path: unitCase.image)
                try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                try save(window, to: url)
                print("SCREENSHOT \(unitCase.image)")
                if unitCase.image == "units/effect-multiband-equalizer/added-band.png" {
                    try await captureEQHandleSelection(window, output: output)
                }
            }
        }
    }

    @MainActor
    private func captureEQHandleSelection(_ window: NSWindow, output: URL) async throws {
        func findGraph(in view: NSView) -> EffectPlotInput.Monitor? {
            if let graph = view as? EffectPlotInput.Monitor, graph.input?.bandActions?.enabled.count == 2 {
                return graph
            }
            return view.subviews.lazy.compactMap { findGraph(in: $0) }.first
        }
        func capture(_ name: String) throws {
            try save(window, to: output.appending(path: name))
            print("SCREENSHOT \(name)")
        }
        try await requireKeyWindow(window, for: "Multiband EQ handle selection")
        guard let graph = window.contentView.flatMap(findGraph), let regions = graph.input?.regions,
              regions.count == 2, regions.allSatisfy({ graph.visibleRect.contains(CGPoint(x: $0.rect.midX, y: $0.rect.midY)) })
        else { throw AudioPreferences.Error(message: "The Multiband EQ fixture needs two visible handles.") }
        for (index, shifted, expected, image) in [
            (0, false, [regions[0].control.id], "eq-handle-single-selected.png"),
            (1, true, regions.map(\.control.id), "eq-handle-multiple-selected.png"),
            (1, true, [regions[0].control.id], "eq-handle-toggled-off.png"),
        ] {
            let rect = regions[index].rect
            let location = graph.convert(CGPoint(x: rect.midX, y: rect.midY), to: nil)
            try clickWindow(at: location, in: window, modifiers: shifted ? .shift : [])
            let deadline = ContinuousClock.now + .seconds(2)
            while graph.input?.selected != expected, ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(25))
            }
            guard graph.input?.selected == expected else {
                throw AudioPreferences.Error(message: "Multiband EQ handle selection did not match \(image).")
            }
            try capture(image)
        }
        let left = regions[0].rect, right = regions[1].rect
        let start = CGPoint(x: left.midX - 13, y: min(left.midY, right.midY) - 13)
        let bottom = max(left.midY, right.midY) + 13
        for (shift, finish, expected, image) in [
            (false, CGPoint(x: right.midX + 13, y: bottom), regions.map(\.control.id), "eq-handle-marquee.png"),
            (true, CGPoint(x: left.midX + 13, y: bottom), [regions[1].control.id], "eq-handle-marquee-toggle.png")
        ] {
            func send(_ type: NSEvent.EventType, at point: CGPoint) throws {
                guard let event = NSEvent.mouseEvent(with: type, location: graph.convert(point, to: nil),
                    modifierFlags: shift ? .shift : [], timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1,
                    pressure: type == .leftMouseUp ? 0 : 1) else { throw CocoaError(.featureUnsupported) }
                NSApp.sendEvent(event)
            }
            try send(.leftMouseDown, at: start)
            try send(.leftMouseDragged, at: finish)
            let deadline = ContinuousClock.now + .seconds(2)
            while graph.input?.selected != expected && ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(25))
            }
            guard graph.input?.selected == expected else {
                throw AudioPreferences.Error(message: "Multiband EQ marquee selection did not match \(image).")
            }
            try capture(image)
            try send(.leftMouseUp, at: finish)
            guard graph.input?.selected == expected else {
                throw AudioPreferences.Error(message: "Multiband EQ marquee selection did not survive release.")
            }
        }
    }

    @MainActor
    private func addTrack(_ kind: String, using playback: SoundDeskPlayback) async throws {
        try await editTrack(.init(operation: .add, kind: kind), using: playback)
    }

    @MainActor
    private func editTrack(_ request: TrackEdit, using playback: SoundDeskPlayback) async throws {
        guard playback.editTracks(request) else {
            throw AudioPreferences.Error(message: "Could not queue the fixture track edit.")
        }
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline {
            if let reply = playback.takeTrackMove() {
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                return
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        throw AudioPreferences.Error(message: "Timed out editing the fixture tracks.")
    }

    @MainActor
    private func place(_ request: TimelineClipPlacement, using playback: SoundDeskPlayback) async throws
        -> TimelineClipPlacement.Reply {
        guard playback.place(request) else { throw CocoaError(.fileWriteUnknown) }
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline {
            if let reply = playback.takeClipEdit() {
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                return reply
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        throw CocoaError(.fileWriteUnknown)
    }

    @MainActor
    private func captureProjectSettings(in window: NSWindow, output: URL) async throws {
        showingProjectSettings = true
        for _ in 0..<100 where window.attachedSheet?.isVisible != true {
            try await Task.sleep(for: .milliseconds(50))
        }
        guard let sheet = window.attachedSheet, sheet.isVisible else {
            throw AudioPreferences.Error(message: "Project Settings did not open.")
        }
        try save(sheet, to: output.appending(path: "project-settings.png"))
        print("SCREENSHOT project-settings.png")
        showingProjectSettings = false
        for _ in 0..<100 where window.attachedSheet != nil {
            try await Task.sleep(for: .milliseconds(50))
        }
        guard window.attachedSheet == nil else {
            throw AudioPreferences.Error(message: "Project Settings did not close.")
        }
    }

    @MainActor
    private func captureSettingsSections(output: URL) throws {
        try captureSettingsSection("Appearance", file: "settings-themes.png", output: output) {
            ThemeSettings(selection: .constant(theme.rawValue), catalog: SoundDeskThemeCatalog(),
                          fallback: theme.label)
        }
        let entries: [PluginSettings.Status.Entry] = [
            .init(candidate: .init(format: "vst3", path: "/Plug-ins/Example EQ.vst3"),
                  present: true, plugins: [.init(name: "Example EQ")], state: .init(status: "ready", reason: nil)),
            .init(candidate: .init(format: "vst3", path: "/Plug-ins/Example Compressor.vst3"),
                  present: true, plugins: [], state: .init(status: "quarantined",
                                                          reason: "The plug-in scanner exited with status 1."))
        ]
        try captureSettingsSection("Plug-ins", file: "settings-plugins.png", output: output) {
            PluginSettings.detectedPlugins(entries)
        }
    }

    @MainActor
    private func captureSettingsSection<Content: View>(_ title: String, file: String, output: URL,
                                                        @ViewBuilder content: () -> Content) throws {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 530, height: 170),
                              styleMask: [.titled, .closable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: .darkAqua)
        window.title = title
        window.contentView = NSHostingView(rootView: Form(content: content)
        .formStyle(.grouped)
        .environment(\.soundDeskThemePalette, theme.palette))
        defer { window.close() }
        window.orderFront(nil)
        try save(window, to: output.appending(path: file))
        print("SCREENSHOT \(file)")
    }

    @MainActor
    private func save(_ window: NSWindow, to url: URL) throws {
        guard let content = window.contentView else { throw CocoaError(.fileWriteUnknown) }
        let frame = content.superview ?? content
        frame.layoutSubtreeIfNeeded()
        window.displayIfNeeded()
        let bounds = frame.bounds
        let backingSize = frame.convertToBacking(bounds).size
        guard let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil,
                                            pixelsWide: Int(backingSize.width.rounded()),
                                            pixelsHigh: Int(backingSize.height.rounded()),
                                            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else {
            throw CocoaError(.fileWriteUnknown)
        }
        bitmap.size = bounds.size
        frame.cacheDisplay(in: bounds, to: bitmap)
        guard let data = bitmap.representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        try data.write(to: url)
    }

    private final class WindowReference {
        weak var window: NSWindow?
    }

    private struct WindowReader: NSViewRepresentable {
        let reference: WindowReference

        func makeNSView(context: Context) -> WindowProbe {
            let view = WindowProbe()
            view.reference = reference
            return view
        }

        func updateNSView(_ view: WindowProbe, context: Context) {}

        final class WindowProbe: NSView {
            var reference: WindowReference?

            override func viewDidMoveToWindow() {
                super.viewDidMoveToWindow()
                reference?.window = window
            }
        }
    }
}
#endif
