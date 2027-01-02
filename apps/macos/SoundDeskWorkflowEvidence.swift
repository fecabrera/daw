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
    var timelineSelection = false
    var manualSelectionZoom = false
    enum SelectionPanels: String, CaseIterable {
        case inspector, editor, both
        var editor: Bool { self != .inspector }
        var inspector: Bool { self != .editor }
    }
    var selectionPanels: SelectionPanels?
    var timelineSelectionEffects = false
    var groupGutter: TimelineGroupGutterStage? = nil
    var editorClip: UUID? = nil
    var checkEditorFit = false
    var fitAudioRepeat = false
    var clipOptions = false
    var editorPlayheadPreview: UInt64? = nil
    var midiHorizontalRailHovered = false
    var movePianoViewport = false
    var moveEditorViewport = false
    var trackRenameLocation: TrackNameEdit.Location? = nil
    var arrangementPreview = false
    var tempoEvidence = false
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
    @Entry var soundDeskWorkflowFixture: String?
    @Entry var soundDeskWorkflowDisplay: DisplaySnapshot?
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
                             displaySnapshot: display,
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
        .environment(\.soundDeskWorkflowFixture, fixtureID)
        .environment(\.soundDeskWorkflowDisplay, display)
        .preferredColorScheme(.dark)
        .background(WindowReader(reference: windowReference, pageFrameEnabled: pageFrameEnabled))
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
            logStage("Prepare the demo fixture and open the evidence window")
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
            try await waitForWorkspace("Open the demo workspace")
            for workspace in SoundDeskWorkflowScenario.Workspace.allCases {
                for catalog in CatalogKind.allCases {
                    scenario = .init(workspace: workspace, catalog: catalog)
                    let name = "\(workspace.rawValue)-\(catalog.rawValue).png"
                    try await waitForScenario("Display \(name)")
                    try save(window, to: output.appending(path: name))
                    writeReceipt("SCREENSHOT \(name)")
                }
            }
            for (trackSize, height) in [(1.0, 42), (0.0, 22)] {
                scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: trackSize)
                try await waitFor("Display \(height)-point Timeline tracks") {
                    display.display?.trackHeight?.value == trackSize
                }
                let name = "timeline-track-height-\(height).png"
                try save(window, to: output.appending(path: name))
                writeReceipt("SCREENSHOT \(name)")
            }
            scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 2)
            try await waitForScenario("Restore default Timeline track height")
            guard let audioClip = initial.tracks.first(where: { $0.kind == "audio" })?.clips.first else {
                throw CocoaError(.fileReadCorruptFile)
            }
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: audioClip.id, clipOptions: true)
            try await waitFor("Show Clip Options and close the lower editor") {
                display.workflowAppliedScenario == scenario && display.workflowEditorKind == nil
            }
            try save(window, to: output.appending(path: "timeline-clip-options.png"))
            writeReceipt("SCREENSHOT timeline-clip-options.png")
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: audioClip.id)
            try await waitForEditor(audioClip.id, step: "Open the Audio Editor")
            try save(window, to: output.appending(path: "timeline-audio-editor.png"))
            writeReceipt("SCREENSHOT timeline-audio-editor.png")
            scenario = .init(workspace: .timeline, catalog: .sources, timelineTrackSize: 3,
                             timelineDropSpace: true, editorClip: audioClip.id)
            try await waitFor("Finish the Timeline drop-space fixture") { display.workflowDropSpace != nil }
            try display.workflowDropSpace?.get()
            try save(window, to: output.appending(path: "timeline-drop-space.png"))
            writeReceipt("SCREENSHOT timeline-drop-space.png")
            for (editor, id, other) in [("audio", audioClip.id, beatClip.id), ("beat", beatClip.id, audioClip.id)] {
                scenario = .init(workspace: .timeline, catalog: .sources, editorClip: id)
                try await waitForEditor(id, step: "Open the \(editor) editor before moving its viewport")
                let original = display.display?.editorViewports
                scenario?.moveEditorViewport = true
                try await waitFor("Move the \(editor) editor viewport") {
                    display.display?.editorViewports != original
                }
                let before = editor + "-viewport-before.png"
                try save(window, to: output.appending(path: before))
                writeReceipt("SCREENSHOT " + before)
                for (away, hidden, stage) in [(id, true, "reopened"), (other, false, "returned")] {
                    scenario = .init(workspace: .timeline, catalog: .sources, editorClip: away, clipOptions: hidden)
                    if hidden {
                        try await waitFor("Hide the \(editor) editor behind Clip Options") {
                            display.workflowAppliedScenario == scenario && display.workflowEditorKind == nil
                        }
                    } else {
                        try await waitForEditor(away, step: "Switch away from the \(editor) editor")
                    }
                    scenario = .init(workspace: .timeline, catalog: .sources, editorClip: id)
                    try await waitForEditor(id, step: "Restore the \(editor) editor (\(stage))")
                    let file = editor + "-viewport-" + stage + ".png"
                    try save(window, to: output.appending(path: file))
                    writeReceipt("SCREENSHOT " + file)
                }
            }
            try await captureRepeatedAudio(window, output: output, manifest: manifest, recovery: recovery, clip: audioClip)
            try await waitForWorkspace("Restore the demo before opening MIDI")
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip.id)
            try await waitForEditor(clip.id, step: "Open the MIDI Editor")
            try save(window, to: output.appending(path: "timeline-midi-editor.png"))
            writeReceipt("SCREENSHOT timeline-midi-editor.png")
            scenario?.midiHorizontalRailHovered = true
            try await waitForScenario("Show the MIDI horizontal scrollbar hover")
            try save(window, to: output.appending(path: "timeline-midi-horizontal-scrollbar-hover.png"))
            writeReceipt("SCREENSHOT timeline-midi-horizontal-scrollbar-hover.png")
            scenario?.midiHorizontalRailHovered = false
            scenario?.editorPlayheadPreview = 12_000
            try await waitForScenario("Show the MIDI playhead preview")
            try save(window, to: output.appending(path: "timeline-midi-editor-playhead-preview.png"))
            writeReceipt("SCREENSHOT timeline-midi-editor-playhead-preview.png")
            let pianoBefore = display.display?.editorViewports?.midi
            scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip.id, movePianoViewport: true)
            try await waitFor("Move the piano roll viewport") {
                display.workflowAppliedScenario == scenario && display.display?.editorViewports?.midi != pianoBefore
            }
            try save(window, to: output.appending(path: "piano-viewport-before.png"))
            writeReceipt("SCREENSHOT piano-viewport-before.png")
            for (options, name) in [(true, "piano-viewport-reopened"), (false, "piano-viewport-returned")] {
                scenario = .init(workspace: .timeline, catalog: .sources, editorClip: audioClip.id, clipOptions: options)
                if options {
                    try await waitFor("Hide the piano roll behind Clip Options") {
                        display.workflowAppliedScenario == scenario && display.workflowEditorKind == nil
                    }
                } else {
                    try await waitForEditor(audioClip.id, step: "Switch from the piano roll to Audio")
                }
                scenario = .init(workspace: .timeline, catalog: .sources, editorClip: clip.id)
                try await waitForEditor(clip.id, step: "Display \(name)")
                try save(window, to: output.appending(path: name + ".png"))
                writeReceipt("SCREENSHOT " + name + ".png")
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
            logStage("Delete MIDI notes")
            try await checkMIDINoteDeletion(window, output: output, manifest: editorFolder.appending(path: "project.json"),
                                            recovery: recovery, clip: clip.id)
            try await captureTimelineTrackSelection(window, output: output, manifest: manifest, recovery: recovery,
                                                    manualZoom: true)
            try await captureTimelineTrackSelection(window, output: output, manifest: manifest, recovery: recovery,
                                                    manualZoom: false)
            for panels in SoundDeskWorkflowScenario.SelectionPanels.allCases {
                try await captureTimelineTrackSelection(window, output: output, manifest: manifest, recovery: recovery,
                                                        manualZoom: true, panels: panels)
            }
            try await captureMasterEffectsSelection(window, output: output, manifest: manifest, recovery: recovery)
            logStage("Capture the fixed Timeline background at both scroll edges")
            try await captureTimelineBackground(window, output: output, manifest: manifest, recovery: recovery)
            logStage("Open a grouped project with overflowing Mixer banks")
            try await captureOpenedMixerGutters(window, output: output, manifest: manifest, recovery: recovery)
            window.setContentSize(originalSize)
            try await captureArrangementBorders(window, output: output, recovery: recovery)
            try await captureTimelineGroupGutters(window, output: output, manifest: manifest, recovery: recovery)
            scenario = nil
            self.project = try await playback.loadDocument()
            self.playback = playback
            fixtureID = "demo"
            logStage("Select catalog items and toggle folders")
            try await captureCatalogClicks(window, output: output)
            logStage("Open and close Project Settings")
            try await captureProjectSettings(in: window, output: output)
            logStage("Capture App Settings sections")
            try await captureSettingsSections(output: output)
            logStage("Capture Mixer stack overflow")
            try await captureMixerStackOverflow(window, output: output, manifest: manifest, recovery: recovery)
            logStage("Capture input monitoring")
            try await captureInputMonitoring(window, output: output, manifest: manifest, recovery: recovery)
            scenario = nil
            logStage("Restore the editing fixture")
            self.project = try await playback.loadDocument()
            self.playback = playback
            fixtureID = "demo"
            try await waitForWorkspace("Restore the editable demo")
            logStage("Rename Beat subtracks")
            try await captureSubtrackRename(window, output: output, playback: playback, track: beat.id, clip: beatClip.id)
            logStage("Run the editing checklist")
            try await captureEditing(window, output: output, playback: playback, beat: beat.id)
            for (name, height) in [("mixer-resize-before", MixerStripMetrics.defaultFaderHeight),
                                   ("mixer-resize-after", MixerStripMetrics.defaultFaderHeight - 42)] {
                scenario = .init(workspace: .mixer, catalog: .sources, mixerFaderHeight: height)
                try await waitForScenario("Display \(name)")
                try save(window, to: output.appending(path: "\(name).png"))
                writeReceipt("SCREENSHOT \(name).png")
            }
            try await captureMixerStack(window, output: output, manifest: manifest, recovery: recovery)
            // Fit the unit strip and attached modulation plots in the same capture.
            window.setContentSize(NSSize(width: 1600, height: 800))
            try await captureSamplerDrop(window, output: output, manifest: manifest, recovery: recovery)
            scenario = nil
            let componentPlayback = try SoundDeskPlayback(manifest: editorFolder.appending(path: "project.json"),
                                                          accessURL: nil, recoveryRoot: recovery.appending(path: "component-drops"))
            self.project = try await componentPlayback.loadDocument()
            self.playback = componentPlayback
            fixtureID = "component-drops"
            try await waitForWorkspace("Open the dedicated Instrument component fixture")
            scenario = .init(workspace: .instrument, catalog: .components,
                             unitCase: .init(image: "", track: midi.id, page: .main, layer: nil))
            try await waitFor("Select the component fixture's instrument track") {
                display.workflowAppliedScenario == scenario
                    && display.workflowTrackKeyboard.selection == [.init(track: midi.id)]
            }
            try await requireKeyWindow(window, for: "instrument component drops")
            display.workflowComponentCapture = (window, {
                try await requireKeyWindow(window, for: "instrument component drops")
            }, { point in
                try clickWorkspace(at: point, in: window)
            }, { name in
                try await saveSettled(window, to: output.appending(path: name + ".png"))
                writeReceipt("SCREENSHOT \(name).png")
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
            writeReceipt("SCREENSHOT instrument-component-drop.png")
            logStage("Delete selected provider units")
            try await captureProviderDeletion(window, output: output, manifest: manifest, recovery: recovery)
            try await captureUnits(window, output: output, recovery: recovery)
            writeReceipt("Native workflow capture completed.")
            NSApp.terminate(nil)
        } catch {
            FileHandle.standardError.write(Data("Native workflow capture failed: [\(display.workflowStage)] \(error)\n".utf8))
            if let path = ProcessInfo.processInfo.environment["DAW_WORKFLOW_SCREENSHOTS"],
               let window = windowReference.window, window.isVisible {
                do {
                    let name = "native-workflow-failure.png"
                    try save(window, to: URL(filePath: path, directoryHint: .isDirectory).appending(path: name))
                    writeReceipt("SCREENSHOT \(name)")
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
        try await waitForWorkspace("Open the input monitoring fixture")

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
                try await waitFor("Apply \(workspace.rawValue) input monitoring (\(stage))") {
                    display.workflowAppliedScenario == scenario && display.workflowInputMonitors == monitors
                        && display.workflowTrackKeyboard.selection == [.init(track: current)]
                }
                let name = "\(workspace.rawValue)-input-monitor-\(stage).png"
                try save(window, to: output.appending(path: name))
                writeReceipt("SCREENSHOT \(name)")
            }
            for mode in [SoundDeskProject.Track.MIDIInput.Monitor.on, .off] {
                scenario = .init(workspace: workspace, catalog: .effects,
                                 editing: .midiMonitor(.init(track: midi.id), mode))
                _ = try await awaitEditedProject("set MIDI monitoring \(mode.rawValue)", using: monitorPlayback) {
                    $0.tracks.first(where: { $0.id == midi.id })?.midiOptions?.monitor == mode
                }
                let name = "\(workspace.rawValue)-midi-input-monitor-\(mode.rawValue).png"
                try save(window, to: output.appending(path: name))
                writeReceipt("SCREENSHOT \(name)")
            }
        }
    }

    private func writeReceipt(_ line: String) {
        // Keep receipts already earned if the process exits before stdio can flush.
        FileHandle.standardOutput.write(Data("\(line)\n".utf8))
    }

    private func logStage(_ name: String) {
        display.workflowStage = name
        FileHandle.standardError.write(Data("Native workflow stage: \(name)\n".utf8))
    }

    private func waitFor(_ step: String, timeout: Duration = .seconds(8), detail: () -> String = { "" },
                         until ready: () -> Bool) async throws {
        logStage(step)
        let deadline = ContinuousClock.now + timeout
        repeat {
            if ready() { return }
            try await Task.sleep(for: .milliseconds(25))
        } while ContinuousClock.now < deadline
        let state = detail()
        throw AudioPreferences.Error(message: "Timed out waiting for \(step)." + (state.isEmpty ? "" : " " + state))
    }

    private func waitForWorkspace(_ step: String) async throws {
        try await waitFor(step, detail: {
            "Expected fixture \(fixtureID), active fixture \(display.workflowFixture ?? "none"), editable \(display.workflowCanEditTracks)."
        }) {
            display.workflowFixture == fixtureID && display.workflowCanEditTracks
        }
    }

    private func waitForScenario(_ step: String) async throws {
        try await waitFor(step) {
            display.workflowFixture == fixtureID && display.workflowAppliedScenario == scenario
        }
    }

    private func waitForEditor(_ clip: UUID, step: String) async throws {
        try await waitFor(step, detail: { "Active editor clip: \(String(describing: display.workflowEditorClip))." }) {
            display.workflowFixture == fixtureID && display.workflowAppliedScenario == scenario
                && display.workflowEditorClip == clip
        }
    }

    @MainActor
    private func capturePortableViewports(_ window: NSWindow, output: URL, recovery: URL,
                                          manifest: URL, expected: ProjectEditorViewports?, suffix: String) async throws {
        scenario = nil
        project = nil
        playback = nil
        let reopened = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        let loaded = try await reopened.loadDocument()
        guard let baseline = expected ?? loaded.display?.editorViewports else { throw CocoaError(.fileReadCorruptFile) }
        project = loaded
        playback = reopened
        fixtureID = suffix
        try await waitForWorkspace("Open the \(suffix) viewport fixture")
        for (editor, before) in [("audio", baseline.audio), ("midi", baseline.midi), ("beat", baseline.beat)] {
            logStage("Restore the \(editor) viewport (\(suffix))")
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
            writeReceipt("SCREENSHOT " + file)
        }
        if suffix == "from-egui" {
            let clicks = try await captureEditorRefits(window, output: output, project: loaded, useButton: false)
            let buttons = try await captureEditorRefits(window, output: output, project: loaded, useButton: true)
            guard clicks == buttons else {
                throw AudioPreferences.Error(message: "Double-click rulers \(clicks) differ from Fit Clip \(buttons).")
            }
        }
    }

    @MainActor
    private func captureEditorRefits(_ window: NSWindow, output: URL, project: SoundDeskProject,
                                     useButton: Bool) async throws -> [DisplaySnapshot.EditorRulerReading] {
        // Start both gestures at the same saved zoom and scroll, independent of the Beat handoff.
        let action = useButton ? "Fit Clip" : "double-click"
        scenario = nil
        fixtureID = "editor-refits-" + action
        display.workflowFitClipButton = nil
        display.workflowTimelineSelectionPoints = [:]
        try await waitForWorkspace("Mount a fresh Timeline for \(action)")
        var readings: [DisplaySnapshot.EditorRulerReading] = []
        for kind in ["audio", "midi", "beat"] {
            guard let clip = project.tracks.first(where: { $0.kind == kind })?.clips.first else {
                throw CocoaError(.fileReadCorruptFile)
            }
            scenario = .init(workspace: .timeline, catalog: .sources, timelineTrackSize: 0,
                             editorClip: clip.id, checkEditorFit: true)
            try await waitForEditor(clip.id, step: "Show the restored \(kind) editor for \(action)")
            func target() -> CGPoint? {
                guard display.workflowCanEditTracks, display.workflowEditorKind == kind,
                      display.workflowEditorClip == clip.id, display.workflowFixture == fixtureID,
                      let point = useButton ? display.workflowFitClipButton : display.workflowTimelineSelectionPoints[clip.id.uuidString],
                      let content = window.contentView, CGRect(origin: .zero, size: content.bounds.size).contains(point),
                      NSEvent.pressedMouseButtons == 0 else { return nil }
                return point
            }
            func state() -> String {
                "Target \(String(describing: target())), Fit Clip \(String(describing: display.workflowFitClipButton)), "
                    + "editable \(display.workflowCanEditTracks), ruler \(String(describing: display.workflowEditorRuler)). "
                    + inputState(window)
            }
            func matches(_ ruler: DisplaySnapshot.EditorRulerReading) -> Bool {
                ruler.label.lowercased() == kind + " ruler" && ruler.width > 0 && ruler.framesPerPoint > 0
            }
            try await requireKeyWindow(window, for: "\(action) for \(kind)")
            try await waitFor("Reveal the \(kind) clip and restored ruler", detail: state) {
                guard let ruler = display.workflowEditorRuler, matches(ruler) else { return false }
                if kind == "beat", let y = project.display?.editorViewports?.beat?.verticalScroll {
                    guard let visible = display.workflowBeatOffsetY, abs(visible - y) < 1 else { return false }
                }
                return target() != nil && ruler.offset > 1 && Double(clip.lengthFrames) / ruler.framesPerPoint > ruler.width + 1
            }
            func capture(_ stage: String) throws {
                let file = kind + "-double-click-" + stage + ".png"
                try save(window, to: output.appending(path: file))
                writeReceipt("SCREENSHOT " + file)
            }
            if !useButton { try capture("before") }
            guard let point = target(), window.isKeyWindow else { throw AudioPreferences.Error(message: state()) }
            for count in 1...(useButton ? 1 : 2) {
                try clickWorkspace(at: point, in: window, queued: true, clickCount: count)
            }
            try await waitFor("Fit the \(kind) clip with \(action)", detail: state) {
                guard display.workflowEditorClip == clip.id, let ruler = display.workflowEditorRuler,
                      matches(ruler) else { return false }
                return abs(ruler.offset) < 1 && abs(Double(clip.lengthFrames) / ruler.framesPerPoint - ruler.width) < 1
            }
            guard let ruler = display.workflowEditorRuler else { throw AudioPreferences.Error(message: state()) }
            readings.append(ruler)
            if !useButton { try capture("fitted") }
        }
        return readings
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
        try await waitForWorkspace("Open the repeated Audio fixture")
        scenario?.fitAudioRepeat = true
        scenario?.editorClip = clip.id
        try await waitForEditor(clip.id, step: "Open repeated Audio in the editor")
        let file = "timeline-audio-editor-repeat.png"
        let url = output.appending(path: file)
        try save(window, to: url)
        try checkRepeatedAudioOutline(url)
        writeReceipt("SCREENSHOT \(file)")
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
        display.workflowTempoTargets = nil
        display.workflowTempoHover = nil
        scenario = .init(workspace: .timeline, catalog: .effects, tempoEvidence: true)
        try await waitForWorkspace("Open the Timeline arrangement fixture")
        try await waitForScenario("Show the Timeline arrangement lanes")
        let file = "timeline-arrangement-borders.png"
        try save(window, to: output.appending(path: file))
        writeReceipt("SCREENSHOT \(file)")
        scenario?.arrangementPreview = true
        try await waitForScenario("Preview the Timeline arrangement drag")
        let preview = "timeline-arrangement-drag.png"
        try save(window, to: output.appending(path: preview))
        writeReceipt("SCREENSHOT \(preview)")
        scenario?.arrangementPreview = false
        try await waitForScenario("End the arrangement drag preview")
        guard let original = project?.timing?.tempos, original.count == 2, let active = original.last,
              let content = window.contentView else { throw CocoaError(.fileReadCorruptFile) }
        let wasAcceptingMouseMoves = window.acceptsMouseMovedEvents
        window.acceptsMouseMovedEvents = true
        defer {
            window.acceptsMouseMovedEvents = wasAcceptingMouseMoves
            display.workflowHoldTempoReply = false
        }

        func readyTargets() -> DisplaySnapshot.TempoTargets? {
            guard let targets = display.workflowTempoTargets, display.workflowCanEditTracks,
                  NSEvent.pressedMouseButtons == 0 else { return nil }
            let bounds = CGRect(origin: .zero, size: content.bounds.size)
            return bounds.contains(targets.point) && bounds.contains(targets.space) ? targets : nil
        }
        func detail() -> String {
            "Tempo targets: \(String(describing: display.workflowTempoTargets)). Hover: "
                + "\(display.workflowTempoHover ?? "none"). Presentation: \(String(describing: display.workflowTempoPresentation)). "
                + inputState(window)
        }
        func capturePendingTempo(_ name: String,
                                 matching: ([DisplaySnapshot.TempoPresentation.Point]) -> Bool) async throws
            -> [DisplaySnapshot.TempoPresentation.Point] {
            try await waitFor("Render \(name) with the Tempo reply held", detail: detail) {
                guard let presentation = display.workflowTempoPresentation, presentation.pending else { return false }
                return matching(presentation.points)
            }
            guard let points = display.workflowTempoPresentation?.points else { throw CocoaError(.featureUnsupported) }
            let file = name + ".png"
            try await saveSettled(window, to: output.appending(path: file))
            guard display.workflowTempoPresentation == .init(points: points, pending: true) else {
                throw AudioPreferences.Error(message: "The pending Tempo curve changed before publication.")
            }
            writeReceipt("SCREENSHOT " + file)
            display.workflowHoldTempoReply = false
            return points
        }
        func confirmPublishedTempo(_ points: [DisplaySnapshot.TempoPresentation.Point]) async throws {
            try await waitFor("Keep the same Tempo points through publication", detail: detail) {
                display.workflowTempoPresentation == .init(points: points, pending: false)
            }
        }
        func hover(_ target: KeyPath<DisplaySnapshot.TempoTargets, CGPoint>, expected: String) async throws {
            try await requireKeyWindow(window, for: "Tempo \(expected)")
            guard let point = readyTargets()?[keyPath: target] else { throw CocoaError(.featureUnsupported) }
            let y = content.isFlipped ? point.y : content.bounds.height - point.y
            guard let move = NSEvent.mouseEvent(with: .mouseMoved, location: content.convert(.init(x: point.x, y: y), to: nil),
                modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 0, pressure: 0) else { throw CocoaError(.featureUnsupported) }
            NSApp.postEvent(move, atStart: false)
            try await waitFor("Show Tempo \(expected) hover", detail: detail) { display.workflowTempoHover == expected }
            let name = "timeline-tempo-\(expected).png"
            try save(window, to: output.appending(path: name))
            writeReceipt("SCREENSHOT " + name)
        }

        try await waitFor("Reveal the existing Tempo point and empty line", detail: detail) { readyTargets() != nil }
        try await hover(\.point, expected: "point")
        try await hover(\.space, expected: "preview")
        let before = try await playback.loadDocument()
        guard let tempos = before.timing?.tempos, tempos.count == original.count,
              zip(tempos, original).allSatisfy({ pair in
                  pair.0.id == pair.1.id && pair.0.startFrame == pair.1.startFrame && pair.0.bpm == pair.1.bpm
              }) else { throw AudioPreferences.Error(message: "Tempo hover changed the project.") }
        try await requireKeyWindow(window, for: "Insert a Tempo point")
        guard let targets = readyTargets(), window.isKeyWindow, display.workflowTempoHover == "preview" else {
            throw AudioPreferences.Error(message: "The Tempo preview lost readiness. " + detail())
        }
        func doubleClick(at point: CGPoint) throws {
            for count in 1...2 {
                try clickWorkspace(at: point, in: window, queued: true, clickCount: count)
            }
        }
        display.workflowHoldTempoReply = true
        try doubleClick(at: targets.space)
        let insertPreview = try await capturePendingTempo("timeline-tempo-inserted") { points in
            points.count == original.count + 1 && points.contains { $0.frame == targets.frame && $0.bpm == active.bpm }
        }
        _ = try await awaitEditedProject("Insert a Tempo point at the previewed frame", using: playback) {
            guard let tempos = $0.timing?.tempos, tempos.count == original.count + 1,
                  let added = tempos.first(where: { $0.startFrame == targets.frame }) else { return false }
            return added.bpm == active.bpm && original.allSatisfy { initial in
                tempos.contains { $0.id == initial.id && $0.startFrame == initial.startFrame && $0.bpm == initial.bpm }
            }
        }
        try await confirmPublishedTempo(insertPreview)

        try await waitFor("Reveal the inserted Tempo point", detail: detail) {
            readyTargets() != nil && display.workflowTempoHover == "point"
        }
        try await requireKeyWindow(window, for: "Remove the inserted Tempo point")
        guard let point = readyTargets()?.insertion, window.isKeyWindow else {
            throw AudioPreferences.Error(message: "The inserted Tempo point lost readiness. " + detail())
        }
        display.workflowHoldTempoReply = true
        try doubleClick(at: point)
        let removePreview = try await capturePendingTempo("timeline-tempo-removed") { points in
            points.count == original.count && zip(points, original).allSatisfy { point, event in
                point.id == event.id && point.frame == event.startFrame && point.bpm == event.bpm
            }
        }
        _ = try await awaitEditedProject("Remove the double-clicked Tempo point", using: playback) {
            guard let tempos = $0.timing?.tempos, tempos.count == original.count else { return false }
            return zip(tempos, original).allSatisfy { pair in
                pair.0.id == pair.1.id && pair.0.startFrame == pair.1.startFrame && pair.0.bpm == pair.1.bpm
            }
        }
        try await confirmPublishedTempo(removePreview)

        try await waitFor("Reveal the Tempo copy source", detail: detail) { readyTargets() != nil }
        try await requireKeyWindow(window, for: "Option-drag a Tempo point")
        guard let source = readyTargets()?.point, window.isKeyWindow else {
            throw AudioPreferences.Error(message: "The Tempo copy source lost readiness. " + detail())
        }
        let destination = CGPoint(x: source.x, y: source.y - 12)
        func postDrag(_ type: NSEvent.EventType, at point: CGPoint, modifiers: NSEvent.ModifierFlags = []) throws {
            let y = content.isFlipped ? point.y : content.bounds.height - point.y
            let location = content.convert(CGPoint(x: point.x, y: y), to: nil)
            guard let event = NSEvent.mouseEvent(with: type, location: location, modifierFlags: modifiers,
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1) else {
                throw CocoaError(.featureUnsupported)
            }
            NSApp.postEvent(event, atStart: false)
        }
        try postDrag(.leftMouseDown, at: source, modifiers: .option)
        try postDrag(.leftMouseDragged, at: destination, modifiers: .option)
        try await waitFor("Preview the Tempo copy", detail: detail) { display.workflowTempoCopyPreview }
        display.workflowHoldTempoReply = true
        try postDrag(.leftMouseUp, at: destination, modifiers: .option)
        let copyPreview = try await capturePendingTempo("timeline-tempo-copy") { points in
            points.count == original.count + 1 && points.last?.frame == active.startFrame && points.last?.bpm == 109
        }
        let copied = try await awaitEditedProject("Publish the coincident Tempo copy", using: playback) {
            guard let tempos = $0.timing?.tempos, tempos.count == original.count + 1,
                  let copy = tempos.last, copy.startFrame == active.startFrame, copy.bpm == 109 else { return false }
            return zip(tempos, original).allSatisfy { a, b in
                a.id == b.id && a.startFrame == b.startFrame && a.bpm == b.bpm
            }
        }
        try await confirmPublishedTempo(copyPreview)

        try await waitFor("Reveal the Tempo merge source", detail: detail) {
            readyTargets() != nil && display.workflowTempoDropBPM == nil
        }
        try await requireKeyWindow(window, for: "Merge two Tempo points")
        guard let mergeSource = readyTargets()?.point, let survivor = copied.timing?.tempos?.last,
              window.isKeyWindow else {
            throw AudioPreferences.Error(message: "The Tempo merge source lost readiness. " + detail())
        }
        let mergeDestination = CGPoint(x: mergeSource.x, y: mergeSource.y - 12)
        let beforeContact = display.workflowTempoContactPulses
        try postDrag(.leftMouseDown, at: mergeSource)
        try postDrag(.leftMouseDragged, at: mergeDestination)
        try await waitFor("Preview equal BPM before the Tempo merge", detail: detail) {
            display.workflowTempoDropBPM == survivor.bpm
        }
        guard display.workflowTempoContactPulses == beforeContact + 1 else {
            throw AudioPreferences.Error(message: "Matching Tempo points did not request exactly one haptic pulse.")
        }
        try postDrag(.leftMouseDragged, at: CGPoint(x: mergeSource.x, y: mergeSource.y - 8))
        try await waitFor("Leave the matching Tempo point", detail: detail) { display.workflowTempoDropBPM == 105 }
        try postDrag(.leftMouseDragged, at: mergeDestination)
        try await waitFor("Return to the matching Tempo point", detail: detail) { display.workflowTempoDropBPM == survivor.bpm }
        guard display.workflowTempoContactPulses == beforeContact + 2 else {
            throw AudioPreferences.Error(message: "Returning to a matching Tempo point did not request one more haptic pulse.")
        }
        display.workflowHoldTempoReply = true
        try postDrag(.leftMouseUp, at: mergeDestination)
        let mergePreview = try await capturePendingTempo("timeline-tempo-merged") { points in
            points.count == original.count && points.last?.id == survivor.id && points.last?.bpm == survivor.bpm
        }
        _ = try await awaitEditedProject("Merge the matching Tempo points", using: playback) {
            guard let tempos = $0.timing?.tempos, tempos.count == original.count else { return false }
            return tempos.first?.id == original.first?.id && tempos.last?.id == survivor.id
                && tempos.last?.bpm == survivor.bpm
        }
        guard display.workflowTempoContactPulses == beforeContact + 2 else {
            throw AudioPreferences.Error(message: "Releasing matching Tempo points repeated the haptic pulse.")
        }
        try await confirmPublishedTempo(mergePreview)

        try await waitFor("Reveal the Tempo update source", detail: detail) { readyTargets() != nil }
        try await requireKeyWindow(window, for: "Update a Tempo point")
        guard let updateSource = readyTargets()?.point, window.isKeyWindow else {
            throw AudioPreferences.Error(message: "The Tempo update source lost readiness. " + detail())
        }
        let updateDestination = CGPoint(x: updateSource.x, y: updateSource.y - 8)
        try postDrag(.leftMouseDown, at: updateSource)
        try postDrag(.leftMouseDragged, at: updateDestination)
        try await waitFor("Preview the updated BPM", detail: detail) { display.workflowTempoDropBPM == 117 }
        display.workflowHoldTempoReply = true
        try postDrag(.leftMouseUp, at: updateDestination)
        let updatePreview = try await capturePendingTempo("timeline-tempo-update-pending") { points in
            points.count == original.count && points.last?.id == survivor.id && points.last?.bpm == 117
        }
        _ = try await awaitEditedProject("Publish the updated Tempo point", using: playback) {
            $0.timing?.tempos?.last?.id == survivor.id && $0.timing?.tempos?.last?.bpm == 117
        }
        try await confirmPublishedTempo(updatePreview)

        func navigationMonitor(in view: NSView) -> WorkspaceZoomInput.MonitorView? {
            if let monitor = view as? WorkspaceZoomInput.MonitorView,
               !monitor.pinnedScrollRegion.isEmpty, monitor.window === window {
                return monitor
            }
            return view.subviews.lazy.compactMap { navigationMonitor(in: $0) }.first
        }
        func navigate(_ lane: TimelineArrangementEdit.Lane, command: Bool) async throws {
            let step = "\(command ? "Zoom" : "Pan") over \(lane.title)"
            try await waitFor("Reveal input for \(step)", detail: detail) {
                display.workflowCanEditTracks && navigationMonitor(in: content) != nil && NSEvent.pressedMouseButtons == 0
            }
            try await requireKeyWindow(window, for: step)
            guard window.isKeyWindow, display.workflowCanEditTracks, let monitor = navigationMonitor(in: content),
                  let index = TimelineArrangementEdit.Lane.allCases.firstIndex(of: lane),
                  let zoom = display.display?.horizontalZoom, let scroll = display.display?.horizontalScrollSeconds,
                  let scrollEvent = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2,
                                            wheel1: command ? 12 : 0, wheel2: command ? 0 : -36, wheel3: 0) else {
                throw CocoaError(.featureUnsupported)
            }
            if command { scrollEvent.flags = .maskCommand }
            let region = monitor.pinnedScrollRegion
            let top = TimelineArrangement.height(lanes: TimelineArrangementEdit.Lane.allCases.prefix(index))
            let point = CGPoint(x: region.midX, y: region.minY + top + TimelineArrangement.rowHeight(for: lane) / 2)
            guard monitor.visibleRect.contains(point), let event = NSEvent(cgEvent: scrollEvent),
                  monitor.navigate(event, at: point) else {
                throw AudioPreferences.Error(message: "The Timeline did not accept \(step).")
            }
            try await waitFor(step, detail: {
                "Zoom: \(String(describing: display.display?.horizontalZoom)). Offset: \(String(describing: display.display?.horizontalScrollSeconds))."
            }) {
                if command { return (display.display?.horizontalZoom ?? zoom) > zoom }
                return (display.display?.horizontalScrollSeconds ?? scroll) > scroll
            }
        }
        for lane in TimelineArrangementEdit.Lane.allCases {
            try await navigate(lane, command: false)
            try await navigate(lane, command: true)
        }
        let navigated = "timeline-arrangement-navigation.png"
        try save(window, to: output.appending(path: navigated))
        writeReceipt("SCREENSHOT " + navigated)

    }

    @MainActor
    private func captureTimelineTrackSelection(_ window: NSWindow, output: URL, manifest: URL, recovery: URL,
                                               manualZoom: Bool,
                                               panels: SoundDeskWorkflowScenario.SelectionPanels? = nil) async throws {
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        for kind in ["beat", "group", "midi"] {
            try await addTrack(kind, using: playback)
        }
        let initial = try await playback.loadDocument()
        guard let audio = initial.tracks.first, let clip = audio.clips.first,
              let secondAudio = initial.tracks.dropFirst().first, let secondClip = secondAudio.clips.first,
              let beat = initial.tracks.first(where: { $0.kind == "beat" }),
              let group = initial.tracks.first(where: { $0.kind == "group" }),
              let midi = initial.tracks.first(where: { $0.kind == "midi" }) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        try await editTrack(.init(operation: .addSubtrack, trackId: beat.id), using: playback)
        try await editTrack(.init(operation: .collapse, trackId: beat.id, collapsed: false), using: playback)
        let document = try await playback.loadDocument()
        guard let subtrack = document.tracks.first(where: { $0.id == beat.id })?.beat?.subtracks.first else {
            throw CocoaError(.fileReadCorruptFile)
        }
        fixtureID = panels.map { "timeline-marquee-" + $0.rawValue }
            ?? (manualZoom ? "timeline-manual-marquee" : "timeline-track-selection")
        display.workflowClipOptions = nil
        project = document
        self.playback = playback
        display.workflowHighlightedClips = []
        display.workflowTimelineSelectionPoints = [:]
        display.workflowTimelineSelectionHeaders = [:]
        scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 1, timelineSelection: true,
                         manualSelectionZoom: manualZoom, selectionPanels: panels)
        try await waitForWorkspace("Mount the Timeline track selection fixture")
        try await waitForScenario("Show the Timeline track selection fixture")

        let track = SoundDeskProject.Row.ID(track: audio.id)
        let secondTrack = SoundDeskProject.Row.ID(track: secondAudio.id)
        let child = SoundDeskProject.Row.ID(track: beat.id, subtrack: subtrack.id)
        let beatRow = SoundDeskProject.Row.ID(track: beat.id)
        let groupRow = SoundDeskProject.Row.ID(track: group.id)
        let midiRow = SoundDeskProject.Row.ID(track: midi.id)
        func revealPoint(_ target: String, at point: () -> CGPoint?) async throws -> CGPoint {
            func readyPoint() -> CGPoint? {
                guard let point = point(), let content = window.contentView,
                      display.workflowFixture == fixtureID, display.workflowCanEditTracks,
                      NSEvent.pressedMouseButtons == 0,
                      CGRect(origin: .zero, size: content.bounds.size).contains(point) else { return nil }
                return point
            }
            func detail() -> String {
                "Target: \(String(describing: point())). Editable: \(display.workflowCanEditTracks). \(inputState(window))"
            }
            try await waitFor("Reveal Timeline selection target \(target)", detail: detail) {
                readyPoint() != nil
            }
            try await requireKeyWindow(window, for: target)
            guard let point = readyPoint(), window.isKeyWindow else {
                throw AudioPreferences.Error(message: "Timeline selection target \(target) lost readiness. " + detail())
            }
            return point
        }

        func click(_ target: String, _ stage: String, rows: Set<SoundDeskProject.Row.ID> = [],
                   clips: Set<UUID> = [], master: Bool = false, modifiers: NSEvent.ModifierFlags = [],
                   prompt: Bool = false, capture: Bool = true) async throws {
            func targetPoint() -> CGPoint? {
                switch target {
                case "track-header": display.workflowTimelineSelectionHeaders[track]
                case "subtrack-header": display.workflowTimelineSelectionHeaders[child]
                case "beat-header": display.workflowTimelineSelectionHeaders[beatRow]
                case "group-header": display.workflowTimelineSelectionHeaders[groupRow]
                default: display.workflowTimelineSelectionPoints[target]
                }
            }
            func detail() -> String {
                "Tracks: \(display.workflowTrackKeyboard.selection). Clips: \(display.workflowClipSelection). "
                    + "Master: \(display.workflowMasterSelected). Editor: \(display.workflowEditorKind ?? "closed"). "
                    + "Target: \(String(describing: targetPoint())). "
                    + inputState(window)
            }
            let point = try await revealPoint(target, at: targetPoint)
            try clickWorkspace(at: point, in: window, modifiers: modifiers, queued: !prompt)
            let timeout: Duration = prompt ? .milliseconds(250) : .seconds(8)
            try await waitFor("Select Timeline rows for \(stage)", timeout: timeout, detail: detail) {
                display.workflowTrackKeyboard.selection == rows && display.workflowClipSelection == clips
                    && display.workflowMasterSelected == master && NSEvent.pressedMouseButtons == 0
                    && display.workflowEditorKind == nil
            }
            guard capture else { return }
            let name = "timeline-track-selection-\(stage).png"
            try save(window, to: output.appending(path: name))
            writeReceipt("SCREENSHOT " + name)
        }

        func marqueeSelection() async throws {
            let marqueeStart = try await revealPoint("the marquee start") { display.workflowTimelineSelectionPoints["track-lane"] }
            let marqueeEnd = try await revealPoint("the marquee end") { display.workflowTimelineSelectionPoints["second-clip"] }
            guard let content = window.contentView, window.isKeyWindow else { throw CocoaError(.featureUnsupported) }
            let outside = try await revealPoint("empty space beyond the first clip") {
                display.workflowTimelineSelectionPoints["outside-clip"]
            }
            // In the panel fixtures change rows without changing the rectangle width.
            let firstOnly = CGPoint(x: panels == nil ? marqueeEnd.x + 4 : marqueeEnd.x, y: outside.y)
            let both: Set<UUID> = [clip.id, secondClip.id]
            func send(_ type: NSEvent.EventType, _ point: CGPoint) throws {
                guard window.isKeyWindow, CGRect(origin: .zero, size: content.bounds.size).contains(point) else {
                    throw CocoaError(.featureUnsupported)
                }
                let y = content.isFlipped ? point.y : content.bounds.height - point.y
                let location = content.convert(CGPoint(x: point.x, y: y), to: nil)
                guard let event = NSEvent.mouseEvent(with: type, location: location, modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                    eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1) else {
                    throw CocoaError(.featureUnsupported)
                }
                NSApp.postEvent(event, atStart: false)
            }
            func detail() -> String {
                "Width \(String(describing: display.workflowMarqueeWidth)), selection \(display.workflowSelection), "
                    + "export \(String(describing: display.exportSelection.selection?.clips)), "
                    + "options \(String(describing: display.workflowClipOptions)), "
                    + "highlights \(display.workflowHighlightedClips), tracks \(display.workflowTrackKeyboard.selection). "
                    + inputState(window)
            }
            func matches(_ ids: Set<UUID>) -> Bool {
                if let panels {
                    let expected = DisplaySnapshot.ClipOptions(
                        editor: !panels.inspector, focus: ids.isEmpty ? nil : clip.id,
                        targets: [clip.id, secondClip.id].filter(ids.contains),
                        editable: display.workflowMarqueeWidth == nil)
                    // With no owner the lower editor can be absent or behind its empty prompt.
                    let absent = ids.isEmpty && !panels.inspector && display.workflowClipOptions == nil
                    guard absent || display.workflowClipOptions == expected else { return false }
                }
                return display.workflowClipSelection == ids && display.workflowHighlightedClips == ids
                    && display.exportSelection.selection?.clips == ids
                    && display.workflowSelection.primary == (ids.isEmpty ? nil : clip.id)
            }
            func hold(_ endpoint: CGPoint, clips: Set<UUID>) async throws {
                let owners = display.workflowTrackKeyboard.selection
                let width = marqueeStart.x - endpoint.x
                try send(.leftMouseDragged, endpoint)
                try await waitFor("Hold the Timeline marquee at width \(width) over \(clips.count) clips", detail: detail) {
                    guard let actual = display.workflowMarqueeWidth else { return false }
                    return abs(actual - width) < 1 && matches(clips) && display.workflowTrackKeyboard.selection == owners
                }
            }
            try send(.leftMouseDown, marqueeStart)
            try await hold(outside, clips: [])
            try await hold(firstOnly, clips: [clip.id])
            try await hold(marqueeEnd, clips: both)
            try await hold(firstOnly, clips: [clip.id])
            try await hold(outside, clips: [])
            if manualZoom {
                for offset: CGFloat in [8, 0] {
                    try await hold(CGPoint(x: marqueeEnd.x + offset, y: marqueeEnd.y), clips: both)
                }
                let held = panels.map { "timeline-marquee-" + $0.rawValue + ".png" }
                    ?? "timeline-track-selection-marquee-held.png"
                try save(window, to: output.appending(path: held))
                writeReceipt("SCREENSHOT " + held)
            } else {
                // Cross the second row on mouse-up, without an intervening drag event.
                try await hold(firstOnly, clips: [clip.id])
            }
            try send(.leftMouseUp, marqueeEnd)
            let owners: Set<SoundDeskProject.Row.ID> = [track, secondTrack]
            func released() -> Bool {
                display.workflowMarqueeWidth == nil && matches(both) && !display.workflowDraggingClip
                    && display.workflowTrackKeyboard.selection == owners && NSEvent.pressedMouseButtons == 0
            }
            try await waitFor("Select clips and their tracks with the Timeline marquee", detail: detail) { released() }
            if manualZoom {
                let start = try await revealPoint("the cancellation start") { display.workflowTimelineSelectionPoints["track-lane"] }
                try send(.leftMouseDown, start)
                try await hold(firstOnly, clips: [clip.id])
                try await requireKeyWindow(window, for: "Cancel the held Timeline marquee")
                try postKey(to: window, code: 53, character: "\u{1b}", modifiers: [])
                // The drag tracking loop defers queued keys. Dispatch our pair through AppKit
                // while the rectangle is still held so the workspace monitor receives Escape.
                for mask in [NSEvent.EventTypeMask.keyDown, .keyUp] {
                    guard let key = NSApp.nextEvent(matching: mask, until: .distantPast, inMode: .eventTracking, dequeue: false),
                          key.window === window, key.keyCode == 53,
                          let event = NSApp.nextEvent(matching: mask, until: .distantPast, inMode: .eventTracking, dequeue: true)
                    else { throw AudioPreferences.Error(message: "Missing queued Escape event during Timeline drag") }
                    NSApp.sendEvent(event)
                }
                try await waitFor("Restore both clips on Escape", detail: detail) {
                    display.workflowMarqueeWidth == nil && matches(both) && display.workflowTrackKeyboard.selection == owners
                }
                try send(.leftMouseUp, firstOnly)
                try await waitFor("Ignore the cancelled Timeline release", detail: detail) { released() }
            }
        }

        if manualZoom {
            try await marqueeSelection()
            return
        }

        try await click("beat-header", "beat-header", rows: [beatRow], prompt: true)
        try await click("group-lane", "group-lane", rows: [groupRow], prompt: true)
        try await click("beat-lane", "beat-lane", rows: [beatRow], prompt: true)
        try await click("group-header", "group-header", rows: [groupRow], prompt: true)
        try await click("midi-lane", "midi-lane", rows: [midiRow], prompt: true)

        try await click("clip", "before", rows: [track], clips: [clip.id])
        try await click("track-header", "same-header", rows: [track], clips: [clip.id])
        try await click("second-clip", "multi-clip", rows: [track, secondTrack], clips: [clip.id, secondClip.id], modifiers: .shift)
        try await click("track-header", "selected-member-header", rows: [track, secondTrack], clips: [clip.id, secondClip.id])
        try await click("second-clip", "remove-second-clip", rows: [track], clips: [clip.id], modifiers: .shift)
        try await marqueeSelection()
        let marquee = "timeline-track-selection-marquee-clips.png"
        try save(window, to: output.appending(path: marquee))
        writeReceipt("SCREENSHOT " + marquee)
        try await click("empty-lane", "empty-lane")
        try await click("track-header", "track-header", rows: [track])
        try await click("subtrack-lane", "subtrack-lane", rows: [child])
        try await click("track-lane", "track-lane", rows: [track])
        try await click("clip", "clip-before-subtrack", rows: [track], clips: [clip.id])
        try await click("subtrack-header", "subtrack-header", rows: [track, child], modifiers: .shift)
        try await click("empty-header", "empty-header")
        try await click("master-header", "master-header", master: true)
        // A Retina PNG can take longer to encode than the double-click interval.
        // Exercise separate single clicks on the same clip with Master in between.
        try await click("clip", "rapid-clip", rows: [track], clips: [clip.id], capture: false)
        try await click("master-header", "rapid-master", master: true, capture: false)
        try await click("clip", "clip-before-master", rows: [track], clips: [clip.id])
        try await click("master-lane", "master-lane", master: true)
        try await click("empty-lane", "empty-after-master")


        func doubleClick(_ target: String, at point: () -> CGPoint?) async throws {
            let point = try await revealPoint(target, at: point)
            for count in 1...2 {
                try clickWorkspace(at: point, in: window, queued: true, clickCount: count)
            }
        }

        let beforeDoubleClicks = try await playback.loadDocument()
        guard beforeDoubleClicks.tracks.filter({ $0.id == midi.id || $0.id == beat.id })
            .allSatisfy({ $0.clips.isEmpty }) else {
            throw AudioPreferences.Error(message: "A single Timeline click created a pattern.")
        }
        for (kind, trackID) in [("MIDI", midi.id), ("Beat", beat.id)] {
            try await doubleClick("Create a \(kind) pattern") {
                display.workflowTimelineSelectionPoints["\(kind.lowercased())-lane"]
            }
            _ = try await awaitEditedProject("Publish one \(kind) pattern after double-click", using: playback) {
                $0.tracks.first(where: { $0.id == trackID })?.clips.count == 1
            }
        }
        try await doubleClick("Rename the group header") {
            display.workflowTimelineSelectionHeaders[groupRow]
        }
        try await waitFor("Focus the group name editor", detail: { inputState(window) }) {
            window.isKeyWindow && (window.firstResponder as? NSTextView)?.string == group.name
        }
        try postKey(to: window, code: 53, character: "\u{1b}", modifiers: [])
        try await waitFor("Close the group name editor", detail: { inputState(window) }) {
            window.isKeyWindow && display.workflowCanEditTracks && !(window.firstResponder is NSTextView)
        }
    }

    @MainActor
    private func captureMasterEffectsSelection(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                             recoveryRoot: recovery.appending(path: "master-effects-selection"))
        _ = try await playback.loadDocument()
        guard playback.changeTiming(.catalogUnits(.init(kind: .effects, entries: ["daw.compressor"], track: nil))) else {
            throw AudioPreferences.Error(message: "Could not install the Master effect fixture.")
        }
        let deadline = ContinuousClock.now + .seconds(8)
        var installed = false
        while ContinuousClock.now < deadline {
            if let reply = await playback.takeTimingEdit() {
                if let error = reply.error { throw AudioPreferences.Error(message: error) }
                installed = true
                break
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        let document = try await playback.loadDocument()
        guard installed, let effect = document.master.effects?.first else {
            throw AudioPreferences.Error(message: "The Master effect fixture did not publish.")
        }
        scenario = nil
        fixtureID = "master-effects-selection"
        project = document
        self.playback = playback
        display.workflowTimelineSelectionPoints = [:]
        display.workflowEffectsLane = nil
        try await waitForWorkspace("Mount the Master effects selection fixture")
        scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 0,
                         timelineSelection: true, timelineSelectionEffects: true)
        try await waitForScenario("Open the Effects Lane with no track selected")

        func detail() -> String {
            "Selection: \(display.workflowTrackKeyboard.selection). Master: \(display.workflowMasterSelected). "
                + "Effects Lane: \(String(describing: display.workflowEffectsLane)). " + inputState(window)
        }

        func checkLane(master: Bool) async throws {
            let expected = DisplaySnapshot.EffectsLaneState(name: master ? "Master" : nil,
                                                            effects: master ? [effect.id] : [], editable: master)
            try await waitFor(master ? "Show the explicitly selected Master effect" : "Show the empty Effects Lane", detail: detail) {
                display.workflowTrackKeyboard.selection.isEmpty && display.workflowMasterSelected == master
                    && display.workflowEffectsLane == expected && NSEvent.pressedMouseButtons == 0
            }
        }

        func click(_ target: String) async throws {
            func point() -> CGPoint? {
                guard let point = display.workflowTimelineSelectionPoints[target], let content = window.contentView,
                      display.workflowCanEditTracks, NSEvent.pressedMouseButtons == 0,
                      CGRect(origin: .zero, size: content.bounds.size).contains(point) else { return nil }
                return point
            }
            try await waitFor("Reveal Master effects selection target \(target)", detail: detail) { point() != nil }
            try await requireKeyWindow(window, for: target)
            guard let point = point(), window.isKeyWindow else {
                throw AudioPreferences.Error(message: "Master effects selection target \(target) lost readiness. " + detail())
            }
            try clickWorkspace(at: point, in: window, queued: true)
        }

        try await checkLane(master: false)
        try await click("master-header")
        try await checkLane(master: true)
        let before = "effects-lane-master-selected.png"
        try save(window, to: output.appending(path: before))
        writeReceipt("SCREENSHOT " + before)
        try await click("empty-lane")
        try await checkLane(master: false)
        let after = "effects-lane-selection-cleared.png"
        try save(window, to: output.appending(path: after))
        writeReceipt("SCREENSHOT " + after)
    }

    @MainActor
    private func captureTimelineBackground(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        func trackScrollView(in view: NSView) -> NSScrollView? {
            if let scroll = view as? NSScrollView, scroll.hasVerticalScroller, !scroll.hasHorizontalScroller,
               scroll.bounds.width > content.bounds.width / 2, scroll.documentView != nil {
                return scroll
            }
            return view.subviews.lazy.compactMap { trackScrollView(in: $0) }.first
        }
        func lightness(_ image: NSBitmapImageRep, at point: CGPoint) -> CGFloat? {
            let frame = content.superview ?? content
            let local = frame.convert(point, from: nil)
            let bounds = frame.bounds
            let x = Int((local.x - bounds.minX) / bounds.width * CGFloat(image.pixelsWide))
            let top = frame.isFlipped ? local.y - bounds.minY : bounds.maxY - local.y
            let y = Int(top / bounds.height * CGFloat(image.pixelsHigh))
            guard (0..<image.pixelsWide).contains(x), (0..<image.pixelsHigh).contains(y),
                  let color = image.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB) else { return nil }
            return (color.redComponent + color.greenComponent + color.blueComponent) / 3
        }

        var referencePanel: CGFloat?
        var failures: [String] = []
        for (name, source) in [("empty", nil), ("tracks", Optional(manifest))] {
            let playback = try SoundDeskPlayback(manifest: source, accessURL: nil, recoveryRoot: recovery)
            if source != nil {
                for _ in 0..<12 { try await addTrack("audio", using: playback) }
            }
            project = try await playback.loadDocument()
            self.playback = playback
            fixtureID = "timeline-background-\(name)"
            scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 2)
            try await waitForWorkspace("Mount the \(name) Timeline background fixture")
            try await waitForScenario("Show the \(name) Timeline background fixture")
            try await waitFor("Lay out the \(name) Timeline scroll viewport", detail: {
                let scroll = trackScrollView(in: content)
                return "Clip bounds: \(String(describing: scroll?.contentView.bounds)). "
                    + "Document frame: \(String(describing: scroll?.documentView?.frame))."
            }) {
                content.layoutSubtreeIfNeeded()
                guard let scroll = trackScrollView(in: content), let document = scroll.documentView,
                      scroll.scrollerStyle == .overlay, scroll.contentView.bounds.height > 100 else { return false }
                return source == nil || document.frame.height > scroll.contentView.bounds.height + 48
            }
            guard let scroll = trackScrollView(in: content), let document = scroll.documentView else {
                throw CocoaError(.featureUnsupported)
            }
            let clip = scroll.contentView
            let viewport = clip.convert(clip.bounds, to: nil)
            let original = clip.bounds.origin
            let originalDocument = document.bounds.origin
            let top = document.frame.minY
            let bottom = max(top, document.frame.maxY - clip.bounds.height)
            if source == nil {
                referencePanel = lightness(try bitmap(window), at: CGPoint(x: viewport.minX + 50, y: viewport.midY))
            }
            defer {
                document.setBoundsOrigin(originalDocument)
                clip.scroll(to: original)
                scroll.reflectScrolledClipView(clip)
            }
            for (edge, limit, shift, y) in [("top", top, -24.0, viewport.maxY - 12),
                                          ("bottom", bottom, 24.0, viewport.minY + 12)] {
                document.setBoundsOrigin(originalDocument)
                clip.scroll(to: CGPoint(x: original.x, y: limit))
                scroll.reflectScrolledClipView(clip)
                // Move the document presentation within its viewport for one capture.
                // AppKit constrains the clip bounds themselves back to the scroll range.
                let exposedOrigin = originalDocument.y + shift
                document.setBoundsOrigin(CGPoint(x: originalDocument.x, y: exposedOrigin))
                let image = try bitmap(window)
                let file = "timeline-background-\(name)-\(edge).png"
                guard let png = image.representation(using: .png, properties: [:]) else {
                    throw CocoaError(.fileWriteUnknown)
                }
                try png.write(to: output.appending(path: file))
                writeReceipt("SCREENSHOT \(file)")
                let panel = lightness(image, at: CGPoint(x: viewport.minX + 50, y: y))
                let lane = (Int(viewport.midX)..<Int(viewport.maxX - 20)).compactMap {
                    lightness(image, at: CGPoint(x: CGFloat($0), y: y))
                }
                guard abs(clip.bounds.minY - limit) < 1, abs(document.bounds.minY - exposedOrigin) < 1,
                      let panel, let referencePanel, abs(panel - referencePanel) < 0.03,
                      let light = lane.max(), let dark = lane.min(), light - dark > 0.025 else {
                    failures.append("Timeline \(name) \(edge) background. "
                        + "Clip origin: \(clip.bounds.minY) (expected \(limit)). "
                        + "Document origin: \(document.bounds.minY) (expected \(exposedOrigin)). "
                        + "Header: \(String(describing: panel)), reference: \(String(describing: referencePanel)). "
                        + "Grid range: \((lane.max() ?? 0) - (lane.min() ?? 0)).")
                    continue
                }
            }
        }
        guard failures.isEmpty else { throw AudioPreferences.Error(message: failures.joined(separator: " ")) }
    }

    @MainActor
    private func captureOpenedMixerGutters(_ window: NSWindow, output: URL,
                                           manifest: URL, recovery: URL) async throws {
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        let seed = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        let original = try await seed.loadDocument()
        for _ in 0..<12 { try await addTrack("audio", using: seed) }
        for _ in 0..<5 { try await addTrack("return", using: seed) }
        let group = UUID()
        try await editTrack(.init(operation: .group, selection: original.tracks.prefix(2).map(\.id),
                                  trackId: group), using: seed)
        let saved = try await seed.saveAs(parent: recovery, name: "Nested Mixer Open")
        guard let folder = saved.folder else { throw CocoaError(.fileWriteUnknown) }
        let reopened = try SoundDeskPlayback(manifest: URL(filePath: folder).appending(path: "project.json"),
                                             accessURL: nil, recoveryRoot: recovery)
        let snapshot = try await reopened.loadDocument()
        guard snapshot.visibleRows(collapsed: Set(snapshot.tracks.filter { $0.groupCollapsed == true }.map(\.id)))
            .contains(where: { $0.id.track != group && $0.depth > 0 }) else {
            throw AudioPreferences.Error(message: "The reopened fixture must contain visible nested tracks.")
        }
        window.setContentSize(NSSize(width: 1120, height: 850))
        project = snapshot
        playback = reopened
        fixtureID = "opened-mixer-gutters"
        scenario = .init(workspace: .mixer, catalog: .effects)
        try await waitForWorkspace("Reopen the grouped Mixer fixture")
        try await waitForScenario("Show the reopened Mixer")

        func banks(in view: NSView) -> [NSScrollView] {
            if let scroll = view as? NSScrollView, scroll.hasHorizontalScroller, !scroll.hasVerticalScroller,
               scroll.bounds.height > 200 {
                return [scroll]
            }
            return view.subviews.flatMap { banks(in: $0) }
        }
        func waitForAlignment(_ step: String, requireOverflow: Bool) async throws {
            try await waitFor(step, detail: {
                banks(in: content).map { bank in
                    "Bank \(bank.frame), clip \(bank.contentView.bounds), document "
                        + "\(String(describing: bank.documentView?.frame)), style \(bank.scrollerStyle.rawValue)"
                }.joined(separator: ". ")
            }) {
                content.layoutSubtreeIfNeeded()
                let visible = banks(in: content)
                return visible.count == 2 && visible.allSatisfy { bank in
                    let clip = bank.contentView
                    guard bank.scrollerStyle == .overlay, let document = bank.documentView,
                          let outer = bank.enclosingScrollView?.documentView else { return false }
                    let visible = clip.convert(clip.bounds, to: nil)
                    let documentFrame = document.convert(document.bounds, to: nil)
                    let outerFrame = outer.convert(outer.bounds, to: nil)
                    return (!requireOverflow || documentFrame.width > visible.width + 1)
                        && abs(visible.maxY - outerFrame.maxY) < 1
                        && abs(documentFrame.maxY - visible.maxY) < 1
                        && abs(documentFrame.height - visible.height) < 1
                }
            }
        }
        try await waitForAlignment("Align the reopened Mixer banks with Master", requireOverflow: true)
        let scrollingBanks = banks(in: content)
        for bank in scrollingBanks {
            let clip = bank.contentView
            let start = clip.bounds.origin
            clip.scroll(to: CGPoint(x: start.x + 12, y: start.y))
            bank.reflectScrolledClipView(clip)
            guard clip.bounds.minX > start.x, clip.bounds.minY == start.y else {
                throw AudioPreferences.Error(message: "The reopened Mixer bank must scroll horizontally.")
            }
            bank.scrollerStyle = .legacy
        }
        try await waitForAlignment("Align the Mixer banks after scrollbar retile", requireOverflow: true)
        for bank in scrollingBanks {
            let clip = bank.contentView
            clip.scroll(to: CGPoint(x: 0, y: clip.bounds.minY))
            bank.reflectScrolledClipView(clip)
        }
        window.setContentSize(NSSize(width: 1500, height: 850))
        try await waitForAlignment("Reveal the reopened group's children in Mixer", requireOverflow: false)
        let file = "mixer-opened-gutters.png"
        try save(window, to: output.appending(path: file))
        writeReceipt("SCREENSHOT \(file)")
    }

    @MainActor
    private func captureTimelineGroupGutters(_ window: NSWindow, output: URL, manifest: URL, recovery: URL) async throws {
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        _ = try await playback.loadDocument()
        try await addTrack("beat", using: playback)
        guard let beat = try await playback.loadDocument().tracks.first(where: { $0.kind == "beat" }) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        for _ in 0..<2 { try await editTrack(.init(operation: .addSubtrack, trackId: beat.id), using: playback) }
        let fixture = try await playback.loadDocument()
        let members = fixture.tracks.filter { $0.kind == "audio" }.prefix(2).map(\.id)
        guard members.count == 2 else { throw CocoaError(.fileReadCorruptFile) }
        project = fixture
        self.playback = playback
        fixtureID = "timeline-group-gutters"
        scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 0)
        try await waitForWorkspace("Open the Timeline group gutter fixture")

        func stage(_ value: TimelineGroupGutterStage, edit: SoundDeskWorkflowScenario.Editing? = nil) {
            scenario = .init(workspace: .timeline, catalog: .effects, timelineTrackSize: 0, groupGutter: value, editing: edit)
        }
        func waitForGrouping(_ stage: TimelineGroupGutterStage, step: String,
                             matches: (SoundDeskProject) -> Bool) async throws -> SoundDeskProject {
            logStage(step)
            let expectedScenario = scenario
            let deadline = ContinuousClock.now + .seconds(12)
            var detail = "No project snapshot received."
            repeat {
                let model = try await playback.loadDocument()
                let projectMatches = matches(model)
                let activeFixture = display.workflowFixture
                let appliedScenario = display.workflowAppliedScenario
                let scenarioMatches = appliedScenario == expectedScenario
                let receipt = display.workflowGutterEdit
                let published = receipt?.fixture == fixtureID && receipt?.stage == stage
                if published, let error = receipt?.error { throw AudioPreferences.Error(message: "\(step) failed: \(error)") }
                if activeFixture == fixtureID, scenarioMatches, published, projectMatches {
                    writeReceipt("GUTTER EDIT PUBLISHED \(stage)")
                    return model
                }
                let parents = model.tracks.filter { members.contains($0.id) }.map { "\($0.name)=\($0.groupId?.uuidString ?? "root")" }
                detail = "Fixture: \(activeFixture ?? "none") (expected \(fixtureID)). "
                    + "Scenario matches: \(scenarioMatches) (applied gutter stage: \(String(describing: appliedScenario?.groupGutter))). "
                    + "Workspace published: \(published) (receipt: \(String(describing: receipt?.stage)), fixture: \(receipt?.fixture ?? "none")). "
                    + "Project matches: \(projectMatches) (parents: \(parents.joined(separator: ", "))). "
                    + "Workspace editable: \(display.workflowCanEditTracks)."
                try await Task.sleep(for: .milliseconds(25))
            } while ContinuousClock.now < deadline
            throw AudioPreferences.Error(message: "Timed out waiting for \(step). \(detail)")
        }
        func groupID(in model: SoundDeskProject) -> UUID? {
            let tracks = model.tracks.filter { members.contains($0.id) }
            guard tracks.count == members.count, let group = tracks.first?.groupId,
                  tracks.allSatisfy({ $0.groupId == group }),
                  model.tracks.contains(where: { $0.id == group && $0.kind == "group" }) else { return nil }
            return group
        }
        display.workflowGutterEdit = nil
        stage(.prepare, edit: .group(Set(members.map { .init(track: $0) })))
        let grouped = try await waitForGrouping(.prepare, step: "Publish the Timeline gutter group") { groupID(in: $0) != nil }
        guard let group = groupID(in: grouped) else { throw CocoaError(.fileReadCorruptFile) }
        try await saveSettled(window, to: output.appending(path: "timeline-group-gutter-before.png"))
        writeReceipt("SCREENSHOT timeline-group-gutter-before.png")
        scenario = .init(workspace: .mixer, catalog: .effects)
        try await waitForScenario("Show the same grouped tracks in Mixer")
        guard MixerHeader.inset(for: 1) == MixerHeader.height * 0.25,
              MixerHeader.inset(for: 2) == MixerHeader.height * 0.5 else {
            throw AudioPreferences.Error(message: "Mixer gutter depth must add one quarter of the regular header per level.")
        }
        try save(window, to: output.appending(path: "mixer-aligned-headers.png"))
        writeReceipt("SCREENSHOT mixer-aligned-headers.png")
        let mixerProject = try await playback.loadDocument()
        let rows = mixerProject.visibleRows(collapsed: Set(mixerProject.tracks.filter { $0.groupCollapsed == true }.map(\.id)))
        guard let child = rows.last(where: { $0.depth > 0 && $0.id.subtrack == nil }) else {
            throw AudioPreferences.Error(message: "The Mixer gutter fixture must show Group children.")
        }
        try await captureHeldMixerGutter(window, output: output, row: child, name: "mixer-group-child")
        let afterGroup = try await playback.loadDocument()
        guard afterGroup.tracks.map(\.id) == mixerProject.tracks.map(\.id),
              afterGroup.tracks.map(\.groupId) == mixerProject.tracks.map(\.groupId) else {
            throw AudioPreferences.Error(message: "Releasing the Group child in its original slot changed the track order or membership.")
        }

        let original = afterGroup.tracks.map(\.groupId)
        for (state, name) in [(TimelineGroupGutterStage.hold, "hold"), (.outside, "outside"),
                              (.enter, "enter"), (.leave, "leave")] {
            stage(state)
            try await waitForScenario("Show the Timeline group gutter \(name)")
            guard try await playback.loadDocument().tracks.map(\.groupId) == original else {
                throw AudioPreferences.Error(message: "Timeline group preview changed project membership.")
            }
            let file = "timeline-group-gutter-\(name).png"
            try save(window, to: output.appending(path: file))
            writeReceipt("SCREENSHOT \(file)")
        }
        stage(.finish, edit: .ungroup(group))
        let ungrouped = try await waitForGrouping(.finish, step: "Publish the Timeline gutter ungroup") { model in
            !model.tracks.contains { $0.id == group } && members.allSatisfy { id in
                model.tracks.contains { $0.id == id && $0.groupId == nil }
            }
        }
        guard let firstTrack = ungrouped.tracks.first else {
            throw CocoaError(.fileReadCorruptFile)
        }
        // Place the Beat and both children inside the compact Mixer's visible source bank.
        guard playback.editTracks(.init(operation: .move, selection: [beat.id], before: firstTrack.id)) else {
            throw AudioPreferences.Error(message: "Could not queue the Beat fixture move.")
        }
        let beatProject = try await awaitEditedProject("Place the Beat first in the Mixer fixture", using: playback,
                                                      requiresEditableWorkspace: false) {
            $0.tracks.first?.id == beat.id
        }
        project = beatProject
        fixtureID = "mixer-beat-gutter"
        scenario = .init(workspace: .mixer, catalog: .effects)
        try await waitForWorkspace("Show the Beat gutter fixture in Mixer")
        try await waitForScenario("Show the foreground Beat strips")
        guard let beatChild = beatProject.visibleRows(collapsed: [])
            .last(where: { $0.id.track == beat.id && $0.id.subtrack != nil }) else {
            throw AudioPreferences.Error(message: "The Mixer gutter fixture must show Beat children.")
        }
        try await captureHeldMixerGutter(window, output: output, row: beatChild, name: "mixer-beat-child")
        let after = try await playback.loadDocument()
        guard after.tracks.map(\.id) == beatProject.tracks.map(\.id),
              after.tracks.first(where: { $0.id == beat.id })?.beat?.subtracks.map(\.id)
                == beatProject.tracks.first(where: { $0.id == beat.id })?.beat?.subtracks.map(\.id) else {
            throw AudioPreferences.Error(message: "Releasing the Beat child in its original slot changed the strip order.")
        }
        try await captureNestedMixerMoves(window, output: output, manifest: manifest, recovery: recovery)
    }

    @MainActor
    private func captureNestedMixerMoves(_ window: NSWindow, output: URL,
                                         manifest: URL, recovery: URL) async throws {
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
        let initial = try await playback.loadDocument()
        let audio = initial.tracks.filter { $0.kind == "audio" }
        guard audio.count >= 2, let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        let source = audio[0].id
        let child = audio[1].id
        project = initial
        self.playback = playback
        fixtureID = "nested-mixer-moves"
        try await waitForWorkspace("Open the two-level Mixer fixture")
        try await waitForScenario("Show the two-level Mixer workspace")

        func group(_ selection: [UUID], around track: UUID, inside parent: UUID?) async throws -> UUID {
            let id = UUID()
            guard playback.editTracks(.init(operation: .group, selection: selection, trackId: id)) else {
                throw CocoaError(.fileWriteUnknown)
            }
            _ = try await awaitEditedProject("Prepare the nested Mixer groups", using: playback) { project in
                project.tracks.first(where: { $0.id == track })?.groupId == id
                    && project.tracks.first(where: { $0.id == id })?.groupId == parent
            }
            return id
        }
        let outer = try await group([source, child], around: source, inside: nil)
        let inner = try await group([child], around: child, inside: outer)
        project = try await playback.loadDocument()
        fixtureID = "nested-mixer-groups"
        try await waitForWorkspace("Show the two-level Mixer groups")
        try await waitForScenario("Show the nested Mixer rows")

        func shot(_ stage: String) async throws {
            let name = "mixer-nested-move-\(stage).png"
            try await saveSettled(window, to: output.appending(path: name))
            writeReceipt("SCREENSHOT \(name)")
        }
        func findMonitor(in view: NSView) -> EffectStripDragInput.Monitor? {
            if let monitor = view as? EffectStripDragInput.Monitor, monitor.enabled, monitor.axis == .horizontal,
               monitor.strips.contains(source), monitor.strips.contains(inner), monitor.dragHandle != nil { return monitor }
            return view.subviews.lazy.compactMap { findMonitor(in: $0) }.first
        }

        func move(to destination: UUID?, y: CGFloat?, parent: UUID?, stage: String,
                  acrossHeader fraction: CGFloat = 0.5, followsSlide: Bool = true) async throws {
            try await waitFor("Mount the Mixer monitor for \(stage)") { findMonitor(in: content) != nil }
            guard let monitor = findMonitor(in: content), let handle = monitor.dragHandle,
                  let sourceIndex = monitor.strips.firstIndex(of: source),
                  let destinationIndex = monitor.strips.firstIndex(of: destination ?? source) else {
                throw CocoaError(.featureUnsupported)
            }
            let start = CGPoint(x: monitor.layout.starts[sourceIndex] + handle.midX, y: handle.midY)
            let end = CGPoint(x: monitor.layout.starts[destinationIndex] + handle.width * fraction, y: y ?? handle.midY)
            // A folder after the source can slide into its old slot when the gap opens.
            let release = destination != nil && followsSlide ? CGPoint(x: end.x - handle.width, y: end.y) : end
            try await requireKeyWindow(window, for: stage)
            try await waitFor("Reveal the Mixer drag endpoints for \(stage)", detail: {
                "Source \(start), target \(end), release \(release), visible \(monitor.visibleRect)."
            }) {
                let visible = monitor.visibleRect
                return visible.contains(start) && (visible.contains(end) ||
                    (end.y < 0 && (visible.minX..<visible.maxX).contains(end.x)))
                    && (destination == nil || visible.contains(release))
                    && !monitor.controls.contains { $0.contains(start) }
            }
            func send(_ type: NSEvent.EventType, _ point: CGPoint) throws {
                guard let event = NSEvent.mouseEvent(with: type, location: monitor.convert(point, to: nil),
                    modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                    context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { throw CocoaError(.featureUnsupported) }
                monitor.receiveWorkflowEvent(event)
            }
            try send(.leftMouseDown, start)
            try send(.leftMouseDragged, end)
            try await waitFor("Start the Mixer drag for \(stage)") { monitor.dragging }
            try await shot(stage)
            if release != end { try send(.leftMouseDragged, release) }
            try send(.leftMouseUp, release)
            _ = try await awaitEditedProject("Publish the Mixer move for \(stage)", using: playback) { project in
                guard let track = project.tracks.first(where: { $0.id == source }) else { return false }
                return track.groupId == parent
            }
        }

        try await shot("before")
        try await waitFor("Mount the Mixer gutter border fixture") { findMonitor(in: content) != nil }
        guard let monitor = findMonitor(in: content), let handle = monitor.dragHandle,
              let folderIndex = monitor.strips.firstIndex(of: inner),
              let childIndex = monitor.strips.firstIndex(of: child) else { throw CocoaError(.featureUnsupported) }
        let folderX = monitor.layout.starts[folderIndex] + handle.midX
        let childX = monitor.layout.starts[childIndex] + handle.midX
        let seam = MixerHeader.inset(for: 1)
        let image = try bitmap(window)
        let folderLine = try mixerPixel(image, in: monitor, at: CGPoint(x: folderX, y: seam + 0.5))
        let childLine = try mixerPixel(image, in: monitor, at: CGPoint(x: childX, y: seam + 0.5))
        let childBand = try mixerPixel(image, in: monitor, at: CGPoint(x: childX, y: seam + 2))
        func distanceSquared(_ a: SIMD3<Double>, _ b: SIMD3<Double>) -> Double {
            let delta = a - b
            return (delta * delta).sum()
        }
        guard distanceSquared(folderLine, childLine) < 0.0016,
              distanceSquared(childLine, childBand) > 0.0036 else {
            throw AudioPreferences.Error(message: "The nested Mixer gutter border breaks at the strip edge. Folder: \(folderLine), child: \(childLine), gutter fill: \(childBand).")
        }
        try await move(to: inner, y: nil, parent: inner, stage: "into-group")
        try await move(to: nil, y: MixerHeader.inset(for: 1) + 1, parent: outer, stage: "out-one-level")
        try await move(to: nil, y: -8, parent: nil, stage: "above-mixer")

        guard playback.editTracks(.init(operation: .addChild, trackId: outer, kind: "group")) else {
            throw CocoaError(.fileWriteUnknown)
        }
        let emptyProject = try await awaitEditedProject("Create an empty nested Mixer group", using: playback) { project in
            project.tracks.contains { $0.kind == "group" && $0.groupId == outer && $0.id != inner }
        }
        guard let empty = emptyProject.tracks.first(where: { $0.kind == "group" && $0.groupId == outer && $0.id != inner }),
              !emptyProject.tracks.contains(where: { $0.groupId == empty.id }) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        project = emptyProject
        fixtureID = "empty-nested-mixer-group"
        try await waitForWorkspace("Open the empty nested Mixer group")
        try await waitForScenario("Show the empty nested Mixer group")
        try await shot("empty-group-before")
        try await move(to: empty.id, y: MixerHeader.inset(for: 1) + 2, parent: empty.id,
                       stage: "into-empty-group", acrossHeader: 0.87, followsSlide: false)
        try await shot("empty-group-after")
    }

    @MainActor
    private func captureHeldMixerGutter(_ window: NSWindow, output: URL,
                                        row: SoundDeskProject.Row, name: String) async throws {
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        let id = row.id.subtrack ?? row.id.track
        func findMonitor(in view: NSView) -> EffectStripDragInput.Monitor? {
            if let monitor = view as? EffectStripDragInput.Monitor, monitor.enabled, monitor.axis == .horizontal,
               monitor.strips.contains(id), monitor.dragHandle != nil { return monitor }
            return view.subviews.lazy.compactMap { findMonitor(in: $0) }.first
        }
        try await waitFor("Mount the \(name) drag monitor") { findMonitor(in: content) != nil }
        guard let monitor = findMonitor(in: content), let index = monitor.strips.firstIndex(of: id),
              let handle = monitor.dragHandle, let scroll = monitor.enclosingScrollView,
              let document = scroll.documentView else { throw CocoaError(.featureUnsupported) }
        let startX = monitor.layout.starts[index]
        let start = CGPoint(x: startX + handle.width * 0.7, y: handle.midY)
        let translation: CGFloat = 18
        let end = CGPoint(x: start.x + translation, y: start.y)
        let gutterY = MixerHeader.inset(for: row.depth) - 2
        let inside = CGPoint(x: startX + translation * 2, y: gutterY)
        let outside = CGPoint(x: startX + handle.width + translation / 2, y: gutterY)
        let clip = scroll.contentView
        func visibleRegion() -> CGRect {
            monitor.visibleRect.intersection(monitor.convert(clip.bounds, from: clip))
        }
        if !visibleRegion().contains(start) || !visibleRegion().contains(outside) {
            let limit = max(0, document.bounds.width - clip.bounds.width)
            let sourceX = document.convert(CGPoint(x: startX, y: start.y), from: monitor).x
            clip.scroll(to: CGPoint(x: min(limit, max(0, sourceX - 20)), y: clip.bounds.minY))
            scroll.reflectScrolledClipView(clip)
        }
        try await waitFor("Reveal both \(name) drag endpoints", detail: {
            "Start \(start), end \(end), gutter probe \(outside), visible \(visibleRegion())."
        }) {
            let visible = visibleRegion()
            return visible.contains(start) && visible.contains(end)
                && visible.contains(inside) && visible.contains(outside)
                && !monitor.controls.contains { $0.contains(start) }
        }
        try await requireKeyWindow(window, for: name)
        func sample(_ image: NSBitmapImageRep, at position: CGPoint) throws -> SIMD3<Double> {
            try mixerPixel(image, in: monitor, at: position)
        }
        func distance(_ lhs: SIMD3<Double>, _ rhs: SIMD3<Double>) -> Double {
            let delta = lhs - rhs
            return sqrt((delta * delta).sum())
        }
        let before = output.appending(path: "\(name)-before.png")
        try save(window, to: before)
        writeReceipt("SCREENSHOT \(before.lastPathComponent)")
        let resting = try bitmap(window)
        let ancestor = try sample(resting, at: inside)
        let neighbor = try sample(resting, at: outside)
        func send(_ type: NSEvent.EventType, at point: CGPoint) throws {
            let location = monitor.convert(point, to: nil)
            guard let event = NSEvent.mouseEvent(with: type, location: location, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else {
                throw CocoaError(.featureUnsupported)
            }
            monitor.receiveWorkflowEvent(event)
        }
        try send(.leftMouseDown, at: start)
        try send(.leftMouseDragged, at: end)
        try await waitFor("Float the \(name) inside its gutter") { monitor.dragging }
        let held = output.appending(path: "\(name)-held.png")
        try await saveSettled(window, to: held)
        writeReceipt("SCREENSHOT \(held.lastPathComponent)")
        guard let image = NSBitmapImageRep(data: try Data(contentsOf: held)) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        let heldInside = try sample(image, at: inside)
        let heldOutside = try sample(image, at: outside)
        // A shadow can darken either sample. Each must still match its original region more closely.
        guard distance(ancestor, neighbor) > 0.08,
              distance(heldInside, ancestor) < distance(heldInside, neighbor),
              distance(heldOutside, neighbor) < distance(heldOutside, ancestor) else {
            throw AudioPreferences.Error(message: "\(name) gutter moved with the strip. Resting: \(ancestor), \(neighbor). Held: \(heldInside), \(heldOutside).")
        }
        try send(.leftMouseUp, at: end)
        try await waitFor("Release the \(name) in its original slot") { !monitor.dragging }
    }

    private func mixerPixel(_ image: NSBitmapImageRep, in monitor: NSView, at position: CGPoint) throws -> SIMD3<Double> {
        guard let content = monitor.window?.contentView else { throw CocoaError(.featureUnsupported) }
        let frame = content.superview ?? content
        let point = frame.convert(monitor.convert(position, to: nil), from: nil)
        let bounds = frame.bounds
        let px = Int((point.x - bounds.minX) / bounds.width * CGFloat(image.pixelsWide))
        let top = frame.isFlipped ? point.y - bounds.minY : bounds.maxY - point.y
        let py = Int(top / bounds.height * CGFloat(image.pixelsHigh))
        guard (0..<image.pixelsWide).contains(px), (0..<image.pixelsHigh).contains(py),
              let color = image.colorAt(x: px, y: py)?.usingColorSpace(.deviceRGB) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        return SIMD3(Double(color.redComponent), Double(color.greenComponent), Double(color.blueComponent))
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
            writeReceipt("SCREENSHOT \(name)")
        }

        let initialClips = try await playback.loadDocument().tracks.flatMap(\.clips)
        let targets = Array(initialClips.prefix(2).map(\.id))
        guard targets.count == 2, targets.allSatisfy({ id in
            initialClips.contains { $0.id == id && $0.muted != true }
        }) else { throw CocoaError(.fileReadCorruptFile) }
        scenario = .init(workspace: .timeline, catalog: .effects, editing: .selectClips(targets))
        try await waitFor("Select the two Timeline clips") {
            display.workflowClipSelection == Set(targets)
        }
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
            guard topRows.count >= 2, let clip = initial.tracks.flatMap(\.clips).first else {
                throw CocoaError(.fileReadCorruptFile)
            }
            scenario = .init(workspace: workspace, catalog: .effects, editing: .selectClips([clip.id]))
            try await waitForScenario("Prepare a clip selection for the \(workspace.rawValue) track header")
            try await waitFor("Retain the clip selection until selecting a track in \(workspace.rawValue)") {
                display.workflowClipSelection == [clip.id]
            }
            let keyboardStage = "\(workspace.rawValue) track keyboard navigation"
            let request = UUID()
            logStage("\(keyboardStage): reveal the unselected track header")
            scenario = .init(workspace: workspace, catalog: .effects, showMixerEffectRows: workspace == .mixer,
                             trackKeyboard: .init(row: topRows[0].id, request: request))
            var header: CGRect?
            let deadline = ContinuousClock.now + .seconds(5)
            while ContinuousClock.now < deadline {
                if let target = display.workflowTrackHeader, target.request == request,
                   display.workflowTrackKeyboard.selection.isEmpty, display.workflowClipSelection == [clip.id] {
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
                       display.workflowClipSelection.isEmpty, NSEvent.pressedMouseButtons == 0 { return }
                    try await Task.sleep(for: .milliseconds(10))
                }
                let keyboard = display.workflowTrackKeyboard
                let selected = initial.visibleRows(collapsed: [], in: initial.tracks)
                    .filter { keyboard.selection.contains($0.id) }.map(\.name)
                throw AudioPreferences.Error(message: "Track keyboard workflow did not reach \(row.name) in \(workspace.rawValue) after \(action). "
                    + "Actual selection: \(selected). Clips: \(display.workflowClipSelection). Navigation owner: \(String(describing: keyboard.navigationOwner)). "
                    + "AppKit arrow count: \(display.workflowTrackArrowCount). "
                    + "Pressed mouse buttons: \(NSEvent.pressedMouseButtons). Track label frame: \(header). \(inputState(window))")
            }
            try await requireKeyWindow(window, for: keyboardStage)
            logStage("\(keyboardStage): click \(topRows[0].name)")
            try clickWorkspace(at: CGPoint(x: header.midX, y: header.midY), in: window)
            try await awaitSelection(topRows[0], after: "clicking the track header")
            try shot("\(workspace.rawValue)-tracks-keyboard-before.png")
            for (forward, row) in [(true, topRows[1]), (false, topRows[0]), (true, topRows[1])] {
                logStage("\(keyboardStage): \(forward ? "Right Arrow" : "Left Arrow") to \(row.name)")
                let sent = ContinuousClock.now
                let inputCount = display.workflowTrackArrowCount
                try await sendArrow(to: window, forward: forward, stage: keyboardStage)
                try await awaitSelection(row, after: forward ? "Right Arrow" : "Left Arrow")
                guard display.workflowTrackArrowCount == inputCount + 1 else {
                    throw AudioPreferences.Error(message: "Expected one AppKit track header action in \(workspace.rawValue). "
                        + "Observed \(display.workflowTrackArrowCount - inputCount).")
                }
                writeReceipt("TRACK KEYBOARD \(workspace.rawValue) \(sent.duration(to: .now))")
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
                writeReceipt("EDITING PASS mixer-track-drag")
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
            writeReceipt("EDITING PASS tracks-\(workspace.rawValue)")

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
        writeReceipt("EDITING PASS beat-subtracks")

        let initial = try await playback.loadDocument()
        for kind in ["midi", "beat"] {
            guard let track = initial.tracks.first(where: { $0.kind == kind }) else { throw CocoaError(.fileReadCorruptFile) }
            scenario = .init(workspace: .timeline, catalog: .sources, editing: .createPattern(track.id))
            _ = try await awaitProject("create \(kind) clip in Timeline") {
                $0.tracks.first { $0.id == track.id }?.clips.count == track.clips.count + 1
            }
            writeReceipt("EDITING PASS create-\(kind)")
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
            writeReceipt("EDITING PASS \(item)")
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
            try await waitForScenario("Display the Timeline clip move \(name)")
            try shot("timeline-clip-move-\(name).png")
        }
        scenario = .init(workspace: .timeline, catalog: .sources, clipRelease: .finish)
        _ = try await awaitProject("move-clip") {
            clips($0).contains { $0.id == clip.id && $0.startFrame == movedFrame && $0.lengthFrames == clip.lengthFrames }
        }
        try shot("timeline-clip-move-committed.png")
        writeReceipt("EDITING PASS move-clip")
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
        writeReceipt("EDITING PASS instrument-layers")

        func chain(_ project: SoundDeskProject) -> [SoundDeskProject.Effect] {
            project.tracks.first { $0.id == track.id }?.effects ?? []
        }
        scenario = .init(workspace: .timeline, catalog: .effects, editing: .select(.init(track: track.id), showEffects: true))
        try await waitFor("Open the Effects Lane for the selected track") {
            display.workflowEffectsRow == .init(track: track.id) && display.workflowCanEditTracks
        }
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
        try await waitFor("Remove the page frame") { windowReference.pageFrameEnabled == false }
        try shot("effects-lane-frameless.png")
        pageFrameEnabled = true
        try await waitFor("Restore the page frame") { windowReference.pageFrameEnabled == true }
        writeReceipt("EDITING PASS effects-add")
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
        try await waitFor("Select the first effect before the arrow key") {
            display.workflowEffectSelection == [effects[1].id]
        }
        try shot("effects-keyboard-before.png")
        try await sendArrow(to: window, forward: true, stage: "Effects Lane keyboard navigation")
        try await waitFor("Effects Lane Right Arrow selects the next effect") {
            display.workflowEffectSelection == [effects[0].id]
        }
        try shot("effects-keyboard-after.png")
        let effectOrder = [effects[1].id, effects[0].id]
        try await selectUnits(effectOrder, in: window, stage: "Effects Lane Delete")
        try shot("effects-lane-selected.png")
        writeReceipt("EDITING PASS effects-reorder")
        let clipsBeforeUnitDelete = try await playback.loadDocument().tracks.flatMap(\.clips).map(\.id)
        try await sendUnitDelete(effectOrder, to: window, forward: true, stage: "Effects Lane Delete")
        let afterUnitDelete = try await awaitProject("Effects Lane Delete removes both selected effects") { chain($0).isEmpty }
        guard afterUnitDelete.tracks.flatMap(\.clips).map(\.id) == clipsBeforeUnitDelete else {
            throw AudioPreferences.Error(message: "Effects Lane Delete also removed Timeline clips.")
        }
        try shot("effects-lane-deleted.png")
        writeReceipt("EDITING PASS effects-delete")

        scenario?.effects = .add("daw.eq3")
        _ = try await awaitProject("add the first effect for Remove") { chain($0).count == 1 }
        scenario?.effects = .add("daw.drive-v2")
        let menuProject = try await awaitProject("add the second effect for Remove") { chain($0).count == 2 }
        let menuEffects = chain(menuProject).map(\.id)
        scenario?.effects = .select(menuEffects)
        try await waitFor("Select both effects before invoking Remove") {
            display.workflowEffectSelection == Set(menuEffects)
        }
        scenario?.effects = .remove(menuEffects[0])
        _ = try await awaitProject("Effects Lane Remove removes both selected effects") { chain($0).isEmpty }
    }

    private func awaitEditedProject(_ stage: String, using playback: SoundDeskPlayback,
                                    requiresEditableWorkspace: Bool = true,
                                    where matches: (SoundDeskProject) -> Bool) async throws -> SoundDeskProject {
        logStage(stage)
        let deadline = ContinuousClock.now + .seconds(8)
        var modelMatched = false
        repeat {
            let project = try await playback.loadDocument()
            modelMatched = matches(project)
            if modelMatched, display.workflowFixture == fixtureID,
               !requiresEditableWorkspace || display.workflowCanEditTracks { return project }
            try await Task.sleep(for: .milliseconds(25))
        } while ContinuousClock.now < deadline
        throw AudioPreferences.Error(message: "Edit timed out. Project matched: \(modelMatched). "
            + "Fixture: \(display.workflowFixture ?? "none") (expected \(fixtureID)). "
            + "Workspace editable: \(display.workflowCanEditTracks) (required: \(requiresEditableWorkspace)).")
    }

    private func captureCatalogClicks(_ window: NSWindow, output: URL) async throws {
        let entry = "daw.eq3"
        let folder = "EQ"
        scenario = .init(workspace: .timeline, catalog: .effects)
        try await requireKeyWindow(window, for: "Effects catalog clicks")
        try await waitForScenario("Open the Effects catalog")
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }

        func shot(_ stage: String) throws {
            let name = "catalog-click-\(stage).png"
            try save(window, to: output.appending(path: name))
            writeReceipt("SCREENSHOT \(name)")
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

        try await waitFor("Reveal the EQ catalog folder label") {
            CatalogFolderProbe.LabelView.find(folder, in: content) != nil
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
        scenario = nil
        self.project = fixture
        self.playback = playback
        fixtureID = "provider-deletion"
        try await waitForWorkspace("Open the provider deletion fixture")

        func shot(_ name: String) throws {
            try save(window, to: output.appending(path: name))
            writeReceipt("SCREENSHOT \(name)")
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
            try await sendUnitDelete(ids, to: window, forward: forward, stage: "\(field) Delete")
            _ = try await awaitEditedProject("Delete removes both selected \(field)", using: playback) { installed($0) == existing }
            try shot("\(field)-delete-after.png")
        }
    }

    private func selectUnits(_ ids: [UUID], in window: NSWindow, stage: String) async throws {
        var matchingMonitor = "none"
        func endpoint(in view: NSView, for id: UUID) -> (EffectStripDragInput.Monitor, CGPoint)? {
            if let monitor = view as? EffectStripDragInput.Monitor,
               let handle = monitor.dragHandle, ids.allSatisfy(monitor.strips.contains),
               let index = monitor.strips.firstIndex(of: id), monitor.layout.starts.indices.contains(index) {
                matchingMonitor = "enabled \(monitor.enabled), visible \(monitor.visibleRect), starts \(monitor.layout.starts)"
                if monitor.enabled && !monitor.isHiddenOrHasHiddenAncestor {
                    let point = CGPoint(x: monitor.layout.starts[index] + handle.midX, y: handle.midY)
                    return (monitor, point)
                }
            }
            return view.subviews.lazy.compactMap { endpoint(in: $0, for: id) }.first
        }
        func ownsInput() -> Bool { NSApp.isActive && window.isKeyWindow }
        for _ in 0..<3 {
            try await requireKeyWindow(window, for: stage)
            var selectedCount = 0
            for (index, id) in ids.enumerated() {
                var point: CGPoint?
                try await waitFor("\(stage): reveal selection endpoint \(index + 1)", detail: { matchingMonitor }) {
                    if !ownsInput() { return true }
                    guard let content = window.contentView, let (monitor, hit) = endpoint(in: content, for: id) else {
                        return false
                    }
                    if !monitor.visibleRect.contains(hit) {
                        // Wide effects can require scrolling between clicks. Keep the first selection intact.
                        _ = monitor.scrollToVisible(CGRect(x: hit.x - 12, y: hit.y - 4, width: 24, height: 8))
                        return false
                    }
                    point = monitor.convert(hit, to: nil)
                    return true
                }
                guard ownsInput(), let point else { break }
                try clickWindow(at: point, in: window, modifiers: index == 0 ? [] : .shift)
                let expected = Set(ids.prefix(index + 1))
                try await waitFor("\(stage): confirm selection and Delete owner after click \(index + 1)", detail: {
                    "Expected \(expected). Actual \(String(describing: unitDeleteOwner(in: window))). \(inputState(window))"
                }) {
                    if !ownsInput() { return true }
                    let owner = unitDeleteOwner(in: window)
                    return owner?.selection == expected && owner?.editable == true && NSEvent.pressedMouseButtons == 0
                }
                guard ownsInput() else { break }
                selectedCount += 1
            }
            if selectedCount == ids.count { return }
            logStage("\(stage): restore window focus and restart selection before Delete")
        }
        throw AudioPreferences.Error(message: "Lost the key window during unit selection. \(inputState(window))")
    }

    private func unitDeleteOwner(in window: NSWindow) -> (selection: Set<UUID>, editable: Bool)? {
        window.contentView.flatMap { UnitDeleteInput.workflowOwner(in: $0) }
    }

    private func sendUnitDelete(_ ids: [UUID], to window: NSWindow, forward: Bool, stage: String) async throws {
        logStage("\(stage): verify the selected units still own Delete before dispatch")
        try await requireKeyWindow(window, for: stage)
        func ready() -> Bool {
            let owner = unitDeleteOwner(in: window)
            return owner?.selection == Set(ids) && owner?.editable == true && NSEvent.pressedMouseButtons == 0
        }
        if !ready() {
            // A screenshot or window activation can update focus. Reselect before sending a destructive key.
            try await selectUnits(ids, in: window, stage: stage)
        }
        guard ready() else {
            throw AudioPreferences.Error(message: "Expected Delete owner for \(Set(ids)), got "
                + "\(String(describing: unitDeleteOwner(in: window))). \(inputState(window))")
        }
        logStage("\(stage): dispatch through the workspace AppKit handler")
        let previous = display.workflowUnitDeletes
        try postKey(to: window, code: forward ? 117 : 51, character: forward ? "\u{f728}" : "\u{7f}",
                    modifiers: forward ? [.function, .numericPad] : [])
        try await waitFor("\(stage): receive one AppKit Delete dispatch", detail: { inputState(window) }) {
            display.workflowUnitDeletes > previous
        }
        guard display.workflowUnitDeletes == previous + 1 else {
            throw AudioPreferences.Error(message: "Expected one Delete dispatch. Observed \(display.workflowUnitDeletes - previous).")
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
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        var endpoints: (monitor: EffectStripDragInput.Monitor, source: CGPoint, end: CGPoint,
                        between: CGPoint, middle: CGPoint)?
        var detail = "The route drag monitor is unavailable."
        try await waitFor("Reveal all modulation drag endpoints", detail: { detail }) {
            guard let monitor = findMonitor(content), monitor.layout.widths.count == ids.count else { return false }
            let source = CGPoint(x: 4, y: monitor.bounds.midY)
            let end = CGPoint(x: monitor.layout.insertionOffset(at: ids.count) + monitor.layout.gap + 4, y: source.y)
            let between = CGPoint(x: source.x + monitor.layout.starts[1], y: source.y)
            let middle = CGPoint(x: monitor.layout.widths[0] * 0.35, y: source.y)
            let visible = monitor.visibleRect
            guard [source, end, between, middle].allSatisfy(visible.contains) else {
                detail = "Source \(source), end \(end), visible \(visible), window \(content.bounds.size)."
                _ = monitor.scrollToVisible(CGRect(x: source.x - 4, y: source.y - 4, width: end.x + 12, height: 8))
                return false
            }
            endpoints = (monitor, source, end, between, middle)
            return true
        }
        guard let (monitor, source, end, between, middle) = endpoints else { throw CocoaError(.featureUnsupported) }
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
            writeReceipt("SCREENSHOT \(file)")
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
        try await saveSettled(window, to: output.appending(path: "modulation-copy-move-preview.png"))
        writeReceipt("SCREENSHOT modulation-copy-move-preview.png")
        try send(.leftMouseDragged, at: middle, modifiers: .option)
        guard monitor.dragging, await routes().map(\.id) == ids else {
            throw AudioPreferences.Error(message: "Modulation copy: the drag must preview before editing the project.")
        }
        try await saveSettled(window, to: output.appending(path: "modulation-copy-preview.png"))
        writeReceipt("SCREENSHOT modulation-copy-preview.png")
        guard try abs(headingCenter("move-preview") - headingCenter("preview")) <= 3 else {
            throw AudioPreferences.Error(message: "Modulation copy: Option shifted the ghost away from the pointer grip.")
        }
        try send(.leftMouseDragged, at: end, modifiers: .option)
        try await saveSettled(window, to: output.appending(path: "modulation-copy-end-preview.png"))
        writeReceipt("SCREENSHOT modulation-copy-end-preview.png")
        try send(.leftMouseDragged, at: between, modifiers: .option)
        try send(.leftMouseUp, at: between, modifiers: .option)
        let deadline = ContinuousClock.now + .seconds(8)
        while ContinuousClock.now < deadline {
            let saved = await routes()
            if saved.count == 3, saved[0].id == route.id, saved[2].id == original[1].id, !ids.contains(saved[1].id),
               saved[1].destination == route.destination, saved[1].source == route.source,
               saved[1].sidechain == route.sidechain, saved[1].amount == route.amount, saved[1].enabled == route.enabled {
                try await saveSettled(window, to: output.appending(path: "modulation-copy-after.png"))
                writeReceipt("SCREENSHOT modulation-copy-after.png")
                return
            }
            try await Task.sleep(for: .milliseconds(30))
        }
        throw AudioPreferences.Error(message: "Modulation copy: release must insert one matching route in the preview gap.")
    }

    private func checkMIDINoteDeletion(_ window: NSWindow, output: URL, manifest: URL, recovery: URL, clip: UUID) async throws {
        let original = (project, self.playback, fixtureID)
        defer {
            scenario = nil
            (project, self.playback, fixtureID) = original
        }
        let playback = try SoundDeskPlayback(manifest: manifest, accessURL: nil,
                                             recoveryRoot: recovery.appending(path: "midi-note-delete"))
        scenario = nil
        self.project = try await playback.loadDocument()
        self.playback = playback
        fixtureID = "midi-note-delete"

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
        try await waitForEditor(clip, step: "Open MIDI for note deletion")
        func keyWindowOwnsInput() -> Bool {
            NSApp.isActive && window.isKeyWindow && window.isVisible && window.attachedSheet == nil
                && window.firstResponder != nil && !(window.firstResponder is NSTextView) && NSEvent.pressedMouseButtons == 0
        }
        func ready(_ selection: Set<UUID>) -> Bool {
            keyWindowOwnsInput() && display.workflowCanEditTracks && display.workflowMIDIDeleteReady
                && display.workflowMIDINoteSelection == selection
        }
        func deleteState() -> String {
            "Selection: \(display.workflowMIDINoteSelection). Delete ready: \(display.workflowMIDIDeleteReady). "
                + "Visible notes: \(display.workflowMIDINotePoints.count). \(inputState(window))"
        }
        func captureDelete(_ state: String) throws {
            let name = "midi-forward-delete-\(state).png"
            try save(window, to: output.appending(path: name))
            writeReceipt("SCREENSHOT " + name)
        }
        func selectNote(at point: CGPoint, modifiers: NSEvent.ModifierFlags = [], expecting expected: Set<UUID>,
                        step: String) async throws {
            let previousClicks = display.workflowMIDINoteClicks
            try clickWorkspace(at: point, in: window, modifiers: modifiers, queued: true)
            try await waitFor(step, detail: deleteState) {
                !NSApp.isActive || !window.isKeyWindow
                    || display.workflowMIDINoteClicks > previousClicks && ready(expected)
            }
        }
        let keys: [(UInt16, String, NSEvent.ModifierFlags, Int)] = [
            (117, "\u{f728}", [.function, .numericPad], 2), (51, "\u{7f}", [], 1)
        ]
        for (code, character, modifiers, count) in keys {
            try await waitFor("Reveal \(count) editable MIDI notes for key code \(code)", detail: deleteState) {
                display.workflowCanEditTracks && remaining.intersection(display.workflowMIDINotePoints.keys).count >= count
            }
            let ids = display.workflowMIDINotePoints.filter { remaining.contains($0.key) }.sorted {
                ($0.value.x, $0.value.y, $0.key.uuidString) < ($1.value.x, $1.value.y, $1.key.uuidString)
            }.prefix(count).map(\.key)
            let selected = Set(ids)
            guard let first = ids.first else { throw CocoaError(.fileReadCorruptFile) }
            var capturedBefore = false
            for _ in 0..<3 {
                try await requireKeyWindow(window, for: "MIDI note deletion")
                let current = display.workflowMIDINoteSelection
                var expected: Set<UUID> = current.contains(first) ? current : [first]
                // Default SwiftUI focus can change while the editor mounts. Click a
                // rendered note even when the editor reports that it already has focus.
                guard let point = display.workflowMIDINotePoints[first] else { continue }
                try await selectNote(at: point, expecting: expected, step: "Focus the MIDI note grid for key code \(code)")
                guard ready(expected) else { continue }
                for id in ids.dropFirst() where !expected.contains(id) {
                    guard keyWindowOwnsInput(), let point = display.workflowMIDINotePoints[id] else { break }
                    expected.insert(id)
                    try await selectNote(at: point, modifiers: .shift, expecting: expected,
                                         step: "Select and focus MIDI note \(expected.count) for key code \(code)")
                    guard ready(expected) else { break }
                }
                if !ready(selected) { continue }
                if code == 117 && !capturedBefore {
                    try captureDelete("before")
                    capturedBefore = true
                }
                if ready(selected) { break }
            }
            guard ready(selected) else {
                throw AudioPreferences.Error(message: "MIDI notes must own Delete before key code \(code). " + deleteState())
            }
            logStage("Dispatch MIDI note Delete for key code \(code)")
            display.workflowMIDIDeleted = []
            try postKey(to: window, code: code, character: character, modifiers: modifiers)
            try await waitFor("Receive MIDI note Delete for key code \(code)", detail: {
                "Expected \(selected), received \(display.workflowMIDIDeleted). "
                    + "Delete ready: \(display.workflowMIDIDeleteReady). \(inputState(window))"
            }) {
                display.workflowMIDIDeleted == selected
            }
            remaining.subtract(selected)
            let deadline = ContinuousClock.now + .seconds(8)
            logStage("Publish the MIDI note deletion for key code \(code)")
            var actual = try await noteIDs()
            while actual != remaining && ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(25))
                actual = try await noteIDs()
            }
            guard actual == remaining else {
                throw AudioPreferences.Error(message: "Expected MIDI notes \(remaining), found \(actual).")
            }
            if code == 117 {
                try await waitFor("Render the MIDI roll after Forward Delete", detail: deleteState) {
                    display.workflowMIDINoteSelection.isEmpty && display.workflowCanEditTracks
                        && selected.isDisjoint(with: display.workflowMIDINotePoints.keys)
                }
                try captureDelete("after")
            }
        }
        writeReceipt("MIDI note Delete and Backspace passed.")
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

    private func clickWorkspace(at point: CGPoint, in window: NSWindow, modifiers: NSEvent.ModifierFlags = [],
                                queued: Bool = false, clickCount: Int = 1) throws {
        guard let content = window.contentView else { throw CocoaError(.featureUnsupported) }
        let y = content.isFlipped ? point.y : content.bounds.height - point.y
        let location = content.convert(CGPoint(x: point.x, y: y), to: nil)
        try clickWindow(at: location, in: window, modifiers: modifiers, queued: queued, clickCount: clickCount)
    }

    private func clickWindow(at location: CGPoint, in window: NSWindow, modifiers: NSEvent.ModifierFlags = [],
                             queued: Bool = false, clickCount: Int = 1) throws {
        for type: NSEvent.EventType in [.leftMouseDown, .leftMouseUp] {
            guard let event = NSEvent.mouseEvent(with: type, location: location, modifierFlags: modifiers,
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                eventNumber: 0, clickCount: clickCount, pressure: type == .leftMouseDown ? 1 : 0) else {
                throw CocoaError(.featureUnsupported)
            }
            if queued { NSApp.postEvent(event, atStart: false) }
            else { NSApp.sendEvent(event) }
        }
    }

    private func sendArrow(to window: NSWindow, forward: Bool, stage: String) async throws {
        try await requireKeyWindow(window, for: stage)
        let arrow = String(UnicodeScalar(forward ? NSRightArrowFunctionKey : NSLeftArrowFunctionKey)!)
        try postKey(to: window, code: forward ? 124 : 123, character: arrow, modifiers: [.numericPad, .function])
    }

    private func postKey(to window: NSWindow, code: UInt16, character: String,
                         modifiers: NSEvent.ModifierFlags) throws {
        // Use AppKit's event queue so local monitors receive both events through the normal event loop.
        for type: NSEvent.EventType in [.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: modifiers,
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                characters: character, charactersIgnoringModifiers: character, isARepeat: false, keyCode: code) else {
                throw CocoaError(.featureUnsupported)
            }
            NSApp.postEvent(event, atStart: false)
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
                let y = monitor.dragHandle?.midY ?? MixerHeader.height / 2
                return (CGPoint(x: origin, y: y), CGPoint(x: target, y: y))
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
            logStage("\(name): reveal both endpoints before \(cancel ? "the cancellation check" : "the reorder")")
            let (monitor, sourcePoint, targetPoint) = try await waitForVisibleEndpoints()
            if cancel {
                writeReceipt("MIXER DRAG \(name) source \(sourcePoint), target \(targetPoint), visible \(monitor.visibleRect), window \(window.contentView?.bounds.size ?? .zero)")
                try save(window, to: output.appending(path: "\(name)-before.png"))
                writeReceipt("SCREENSHOT \(name)-before.png")
            }
            let start = monitor.convert(sourcePoint, to: nil)
            let end = monitor.convert(targetPoint, to: nil)
            logStage("\(name): begin the drag preview")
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
                try await saveSettled(window, to: output.appending(path: "\(name)-preview.png"))
                writeReceipt("SCREENSHOT \(name)-preview.png")
            }
            logStage("\(name): \(cancel ? "cancel the preview" : "commit the reorder")")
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
        guard let originalSize = window.contentView?.frame.size else { throw CocoaError(.featureUnsupported) }
        window.setContentSize(NSSize(width: 1024, height: 674))
        defer { window.setContentSize(originalSize) }
        func name() async throws -> String? {
            try await playback.loadDocument().tracks.first { $0.id == track }?.beat?.subtracks.first?.name
        }
        let original = try await name()
        scenario = .init(workspace: .timeline, catalog: .sources, timelineTrackSize: 2, editorClip: clip)
        try await waitForEditor(clip, step: "Open Beat for subtrack rename")
        try save(window, to: output.appending(path: "subtrack-rename-before.png"))
        writeReceipt("SCREENSHOT subtrack-rename-before.png")

        for (location, stage, expected) in [
            (TrackNameEdit.Location.trackHeader, "timeline", "Timeline renamed"),
            (.beatEditor, "beat-editor", "Beat editor renamed")
        ] {
            try await requireKeyWindow(window, for: "\(stage) subtrack rename")
            scenario?.trackRenameLocation = location
            let (field, editor, delegate) = try await awaitSubtrackNameField(in: window, stage: stage)
            if location == .trackHeader, !display.workflowTimelineRenameRevealedRow {
                throw AudioPreferences.Error(message: "The compact Timeline did not exercise revealing an offscreen Beat subtrack.")
            }
            let image = "subtrack-rename-\(stage).png"
            try save(window, to: output.appending(path: image))
            writeReceipt("SCREENSHOT \(image)")
            guard window.isKeyWindow, window.firstResponder === editor, field.currentEditor() === editor else {
                throw AudioPreferences.Error(message: "The \(stage) rename field lost focus before commit. \(inputState(window))")
            }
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
            try await waitFor("Close the \(stage) subtrack rename field") {
                display.workflowAppliedScenario == scenario
                    && window.contentView.map { subtrackNameFields(in: $0).isEmpty } == true
            }
        }
    }

    private func awaitSubtrackNameField(in window: NSWindow, stage: String) async throws
        -> (InlineNameField.NameField, NSTextView, InlineNameField.Coordinator) {
        func fields() -> [InlineNameField.NameField] {
            window.contentView.map { subtrackNameFields(in: $0) } ?? []
        }
        var focused: (InlineNameField.NameField, NSTextView, InlineNameField.Coordinator)?
        try await waitFor("Show and focus the \(stage) subtrack rename field", timeout: .seconds(12), detail: {
            let mounted = fields()
            return "Scenario applied: \(display.workflowAppliedScenario == scenario). "
                + "\(display.workflowSubtrackRenameState) Mounted fields: \(mounted.count). "
                + "Field visible: \(mounted.first.map { !$0.visibleRect.isEmpty } ?? false). "
                + "Field editor present: \(mounted.first?.currentEditor() != nil). \(inputState(window))"
        }) {
            let mounted = fields()
            guard display.workflowAppliedScenario == scenario, NSApp.isActive, window.isKeyWindow,
                  mounted.count == 1, let field = mounted.first, !field.visibleRect.isEmpty,
                  let editor = field.currentEditor() as? NSTextView, window.firstResponder === editor,
                  let delegate = field.delegate as? InlineNameField.Coordinator else { return false }
            focused = (field, editor, delegate)
            return true
        }
        guard let focused else { throw CocoaError(.featureUnsupported) }
        return focused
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
                writeReceipt("SCREENSHOT mixer-effect-stack.png")
                for _ in 0..<200 {
                    if try await order() == Array(original.reversed()), display.workflowCanEditTracks {
                        scenario = .init(workspace: .mixer, catalog: .sources, mixerFaderHeight: 48,
                                         showMixerEffectRows: true, editing: .select(.init(track: track.id)))
                        try await waitFor("Select the reordered Mixer effects and open their lane") {
                            display.workflowAppliedScenario == scenario
                                && display.workflowTrackKeyboard.selection == [.init(track: track.id)]
                        }
                        try save(window, to: output.appending(path: "mixer-effect-drag-after.png"))
                        writeReceipt("SCREENSHOT mixer-effect-drag-after.png")
                        writeReceipt("EDITING PASS mixer-effect-drag")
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
        self.playback = playback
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
        func hoverProbe(in view: NSView, for stack: NSScrollView) -> OverlayScrollers.Attachment? {
            if let probe = view as? OverlayScrollers.Attachment,
               probe.hoverEntireViewport, probe.enclosingScrollView === stack { return probe }
            return view.subviews.lazy.compactMap { hoverProbe(in: $0, for: stack) }.first
        }
        let probes = stacks.compactMap { hoverProbe(in: $0, for: $0) }
        guard probes.count == stacks.count else {
            throw AudioPreferences.Error(message: "Both Mixer stacks need their own hover overlay.")
        }
        func moveEvent(in stack: NSScrollView) throws -> NSEvent {
            let center = CGPoint(x: stack.visibleRect.midX, y: stack.visibleRect.midY)
            guard let event = NSEvent.mouseEvent(with: .mouseMoved,
                location: stack.convert(center, to: nil), modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 0, pressure: 0) else {
                throw CocoaError(.featureUnsupported)
            }
            return event
        }
        try await requireKeyWindow(window, for: "Mixer stack scrollbar hover")
        let hoverEvents = try stacks.map(moveEvent(in:))
        probes.forEach { $0.workflowExitPointer() }
        defer { probes.forEach { $0.workflowReleasePointer() } }
        try await waitFor("Leave both Mixer stack overlays idle") {
            probes.allSatisfy { !$0.workflowIsHovering }
        }
        let idle = "mixer-stack-overflow-idle.png"
        try save(window, to: output.appending(path: idle))
        writeReceipt("SCREENSHOT \(idle)")
        for (index, name) in ["effects", "sends"].enumerated() {
            let probe = probes[index]
            let other = probes[1 - index]
            let event = hoverEvents[index]
            let before = probe.workflowVerticalFlashes
            let otherBefore = other.workflowVerticalFlashes
            try await requireKeyWindow(window, for: "Mixer \(name) scrollbar hover")
            probe.workflowMovePointer(with: event)
            // Observe a repeat flash to check that the overlay stays awake under a stationary pointer.
            try await waitFor("Keep only the hovered Mixer \(name) scrollbar awake", detail: {
                "Flashes: \(probe.workflowVerticalFlashes - before), other: \(other.workflowVerticalFlashes - otherBefore). "
                    + inputState(window)
            }) {
                probe.workflowIsHovering && probe.workflowVerticalFlashes > before + 1
                    && !other.workflowIsHovering && other.workflowVerticalFlashes == otherBefore
            }
            let hovered = "mixer-stack-overflow-\(name)-hover.png"
            try save(window, to: output.appending(path: hovered))
            writeReceipt("SCREENSHOT \(hovered)")
            probe.workflowExitPointer()
            try await waitFor("Stop flashing the Mixer \(name) scrollbar after hover") {
                !probe.workflowIsHovering
            }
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
        writeReceipt("SCREENSHOT \(scrolled)")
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
        try await waitForWorkspace("Open the Sampler drop fixture")
        try await waitForScenario("Show Timeline for the Sampler drag")
        try saveSamplerDrop("before", window: window, output: output)
        scenario?.samplerClipAction = .moveInTimeline(clip.id)
        try await waitForScenario("Preview the Audio clip move in Timeline")
        try saveSamplerDrop("timeline-move", window: window, output: output)
        scenario?.samplerClipAction = .begin
        try await waitFor("Reveal the Sampler drop target after the Instrument handoff") {
            display.workflowAppliedScenario == scenario && !display.workflowSamplerDropFrame.isEmpty
        }
        scenario?.samplerClipAction = .hover
        try await waitForScenario("Preview the Sampler source drop")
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
        try await waitForScenario("Display the Sampler with its assigned source")
        try saveSamplerDrop("after", window: window, output: output)
    }

    @MainActor
    private func saveSamplerDrop(_ state: String, window: NSWindow, output: URL) throws {
        let name = "sampler-clip-\(state).png"
        try save(window, to: output.appending(path: name))
        writeReceipt("SCREENSHOT \(name)")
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
                try await waitFor("Display \(unitCase.image)") {
                    display.workflowFixture == fixtureID && display.workflowAppliedScenario == scenario
                        && display.workflowTrackKeyboard.selection == [.init(track: unitCase.track)]
                }
                let url = output.appending(path: unitCase.image)
                try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                try save(window, to: url)
                writeReceipt("SCREENSHOT \(unitCase.image)")
                if unitCase.image == "units/effect-multiband-equalizer/added-band.png" {
                    try await captureEQHandleSelection(window, output: output)
                }
            }
        }
    }

    @MainActor
    private func captureEQHandleSelection(_ window: NSWindow, output: URL) async throws {
        func findGraph(in view: NSView) -> EffectPlotInput.Monitor? {
            if let graph = view as? EffectPlotInput.Monitor, let input = graph.input,
               input.editable, !input.editPending, input.bandActions?.enabled.count == 2,
               graph.window === window, !graph.isHiddenOrHasHiddenAncestor {
                return graph
            }
            return view.subviews.lazy.compactMap { findGraph(in: $0) }.first
        }
        func capture(_ name: String) throws {
            try save(window, to: output.appending(path: name))
            writeReceipt("SCREENSHOT \(name)")
        }
        try await requireKeyWindow(window, for: "Multiband EQ handle selection")
        var visibleGraph: EffectPlotInput.Monitor?
        try await waitFor("Reveal both Multiband EQ handles") {
            guard let graph = window.contentView.flatMap(findGraph), let regions = graph.input?.regions,
                  regions.count == 2 else { return false }
            let handles = regions.reduce(CGRect.null) { $0.union($1.rect) }.insetBy(dx: -15, dy: -15)
            guard graph.visibleRect.contains(handles) else {
                _ = graph.scrollToVisible(handles)
                return false
            }
            visibleGraph = graph
            return true
        }
        guard let graph = visibleGraph, let regions = graph.input?.regions else {
            throw CocoaError(.featureUnsupported)
        }
        func send(_ type: NSEvent.EventType, at point: CGPoint, shifted: Bool) throws {
            guard let event = NSEvent.mouseEvent(with: type, location: graph.convert(point, to: nil),
                modifierFlags: shifted ? .shift : [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1,
                pressure: type == .leftMouseUp ? 0 : 1) else { throw CocoaError(.featureUnsupported) }
            NSApp.postEvent(event, atStart: false)
        }
        func confirmSelection(_ expected: [EffectPlotControl.ID], step: String, pressed: Bool) async throws {
            try await waitFor(step, detail: {
                "Expected \(expected), selected \(String(describing: graph.input?.selected)). "
                    + "Graph first responder: \(window.firstResponder === graph). Graph owns press: \(graph.workflowOwnsPress). "
                    + inputState(window)
            }) {
                graph.input?.selected == expected && graph.workflowOwnsPress == pressed
                    && window.firstResponder === graph
            }
        }
        for (index, shifted, expected, image) in [
            (0, false, [regions[0].control.id], "eq-handle-single-selected.png"),
            (1, true, regions.map(\.control.id), "eq-handle-multiple-selected.png"),
            (1, true, [regions[0].control.id], "eq-handle-toggled-off.png"),
        ] {
            try await requireKeyWindow(window, for: image)
            let rect = regions[index].rect
            let location = CGPoint(x: rect.midX, y: rect.midY)
            try send(.leftMouseDown, at: location, shifted: shifted)
            try send(.leftMouseUp, at: location, shifted: shifted)
            try await confirmSelection(expected, step: "Apply EQ handle selection for \(image)", pressed: false)
            try capture(image)
        }
        let left = regions[0].rect, right = regions[1].rect
        let start = CGPoint(x: left.midX - 13, y: min(left.midY, right.midY) - 13)
        let bottom = max(left.midY, right.midY) + 13
        for (shift, finish, expected, image) in [
            (false, CGPoint(x: right.midX + 13, y: bottom), regions.map(\.control.id), "eq-handle-marquee.png"),
            (true, CGPoint(x: left.midX + 13, y: bottom), [regions[1].control.id], "eq-handle-marquee-toggle.png")
        ] {
            try await requireKeyWindow(window, for: image)
            try send(.leftMouseDown, at: start, shifted: shift)
            try send(.leftMouseDragged, at: finish, shifted: shift)
            try await confirmSelection(expected, step: "Preview EQ marquee selection for \(image)", pressed: true)
            try capture(image)
            try send(.leftMouseUp, at: finish, shifted: shift)
            try await confirmSelection(expected, step: "Release EQ marquee selection for \(image)", pressed: false)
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
        writeReceipt("SCREENSHOT project-settings.png")
        showingProjectSettings = false
        for _ in 0..<100 where window.attachedSheet != nil {
            try await Task.sleep(for: .milliseconds(50))
        }
        guard window.attachedSheet == nil else {
            throw AudioPreferences.Error(message: "Project Settings did not close.")
        }
    }

    @MainActor
    private func captureSettingsSections(output: URL) async throws {
        try await captureSettingsSection("Appearance", file: "settings-themes.png", output: output) {
            ThemeSettings(selection: .constant(theme.rawValue), catalog: SoundDeskThemeCatalog(),
                          fallback: theme.label)
        }
        for (enabled, file) in [(true, "settings-page-frame-on.png"), (false, "settings-page-frame-off.png")] {
            var settings = SoundDeskPageFrame.Settings()
            settings.enabled = enabled
            try await captureSettingsSection("Appearance", file: file, output: output, height: 260) {
                SoundDeskSettings.pageFrameSection(.constant(settings))
            }
        }
        let entries: [PluginSettings.Status.Entry] = [
            .init(candidate: .init(format: "vst3", path: "/Plug-ins/Example EQ.vst3"),
                  present: true, plugins: [.init(name: "Example EQ")], state: .init(status: "ready", reason: nil)),
            .init(candidate: .init(format: "vst3", path: "/Plug-ins/Example Compressor.vst3"),
                  present: true, plugins: [], state: .init(status: "quarantined",
                                                          reason: "The plug-in scanner exited with status 1."))
        ]
        try await captureSettingsSection("Plug-ins", file: "settings-plugins.png", output: output) {
            PluginSettings.detectedPlugins(entries)
        }
    }

    @MainActor
    private func captureSettingsSection<Content: View>(_ title: String, file: String, output: URL,
                                                        height: CGFloat = 170,
                                                        @ViewBuilder content: () -> Content) async throws {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 530, height: height),
                              styleMask: [.titled, .closable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: .darkAqua)
        window.title = title
        var mounted = false
        window.contentView = NSHostingView(rootView: Form(content: content)
            .formStyle(.grouped)
            .environment(\.soundDeskThemePalette, theme.palette)
            .onAppear { mounted = true })
        defer { window.close() }
        window.orderFront(nil)
        try await waitFor("Mount \(file)", detail: {
            "Mounted \(mounted), window visible \(window.isVisible)."
        }) {
            mounted && window.isVisible
        }
        try await saveSettled(window, to: output.appending(path: file))
        writeReceipt("SCREENSHOT \(file)")
    }

    @MainActor
    private func saveSettled(_ window: NSWindow, to url: URL) async throws {
        var previous: Data?
        try await waitFor("Render \(url.lastPathComponent)") {
            guard let image = try? bitmap(window), let bytes = image.bitmapData else { return false }
            let frame = Data(bytes: bytes, count: image.bytesPerRow * image.pixelsHigh)
            defer { previous = frame }
            return previous == frame
        }
        try save(window, to: url)
    }

    private func save(_ window: NSWindow, to url: URL) throws {
        guard let data = try bitmap(window).representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        try data.write(to: url)
    }

    private func bitmap(_ window: NSWindow) throws -> NSBitmapImageRep {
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
        return bitmap
    }

    private final class WindowReference {
        weak var window: NSWindow?
        var pageFrameEnabled: Bool?
    }

    private struct WindowReader: NSViewRepresentable {
        let reference: WindowReference
        let pageFrameEnabled: Bool

        func makeNSView(context: Context) -> WindowProbe {
            let view = WindowProbe()
            view.reference = reference
            return view
        }

        func updateNSView(_ view: WindowProbe, context: Context) {
            reference.pageFrameEnabled = pageFrameEnabled
        }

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
