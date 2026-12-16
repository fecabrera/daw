#if WORKFLOW_EVIDENCE
import AppKit
import SwiftUI

struct TimelineWorkflowScenario: Equatable {
    enum Workspace: String, CaseIterable { case timeline, instrument, mixer }

    let workspace: Workspace
    let catalog: TimelineCatalogKind
    var unitCase: UnitCase? = nil

    struct UnitCase: Decodable, Equatable {
        enum Page: String, Decodable { case effects, layer, lfos, envelopes, main }

        let image: String
        let track: UUID
        let page: Page
        let layer: UUID?

        var instrumentPage: TimelineInstrumentPage {
            switch page {
            case .layer: layer.map(TimelineInstrumentPage.layer) ?? .all
            case .lfos: .lfos
            case .envelopes: .envelopes
            case .effects, .main: .all
            }
        }
    }
}

extension EnvironmentValues {
    @Entry var timelineWorkflowScenario: TimelineWorkflowScenario?
}

struct TimelineWorkflowEvidence: View {
    @State private var windowReference = WindowReference()
    @State private var project: TimelineProject?
    @State private var playback: TimelinePlayback?
    @State private var fixtureID = "demo"
    @State private var scenario: TimelineWorkflowScenario?
    @State private var display = TimelineDisplaySnapshot()
    private let theme = TimelineTheme.graphite
    private let accent = TimelineAccent.lime.color

    var body: some View {
        Group {
            if let playback, let project {
                TimelineView(project: project, playback: playback, accent: accent, theme: theme,
                             documentUpdate: nil, documentActivity: nil, documentExclusive: false,
                             sourceOperationRunning: false, sourceWarnings: [], sourceActionsAvailable: { _ in },
                             inputDevice: nil, midiConnected: false, recordingChanged: { _ in },
                             exportSelectionChanged: { _ in }, displaySnapshot: display,
                             recoveredProject: { _, _ in }, separationAvailable: false, separateClip: { _ in },
                             loadBeatSample: { _, _, _ in }, loadLayerSample: { _, _, _, _ in })
                    .id(fixtureID)
            } else {
                ProgressView()
            }
        }
        .frame(minWidth: 760, minHeight: 420)
        .modifier(TimelinePageFrame(settings: .init(), accent: accent))
        .tint(accent)
        .environment(\.timelineThemePalette, theme.palette)
        .environment(\.timelineWorkflowScenario, scenario)
        .preferredColorScheme(.dark)
        .background(WindowReader(reference: windowReference))
        .task { await capture() }
    }

    @MainActor
    private func capture() async {
        do {
            guard let path = ProcessInfo.processInfo.environment["DAW_WORKFLOW_SCREENSHOTS"],
                  let manifest = Bundle.main.url(forResource: "project", withExtension: "json", subdirectory: "demo") else {
                throw CocoaError(.fileNoSuchFile)
            }
            let output = URL(filePath: path, directoryHint: .isDirectory)
            let recovery = FileManager.default.temporaryDirectory.appending(path: "native-recovery", directoryHint: .isDirectory)
            let playback = try TimelinePlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
            _ = try await playback.loadDocument()
            try await addTrack("midi", using: playback)
            try await addTrack("beat", using: playback)
            self.project = try await playback.loadDocument()
            self.playback = playback

            for _ in 0..<100 {
                if windowReference.window?.isVisible == true { break }
                try await Task.sleep(for: .milliseconds(50))
            }
            guard let window = windowReference.window, window.isVisible else {
                throw CocoaError(.featureUnsupported)
            }
            NSApp.activate()
            window.makeKeyAndOrderFront(nil)
            for workspace in TimelineWorkflowScenario.Workspace.allCases {
                for catalog in TimelineCatalogKind.allCases {
                    scenario = .init(workspace: workspace, catalog: catalog)
                    // Let SwiftUI apply the selection and lay out the workspace and toolbar.
                    try await Task.sleep(for: .milliseconds(250))
                    let name = "\(workspace.rawValue)-\(catalog.rawValue).png"
                    try save(window, to: output.appending(path: name))
                    print("SCREENSHOT \(name)")
                }
            }
            // Fit the unit strip and attached modulation plots in the same capture.
            window.setContentSize(NSSize(width: 1600, height: 800))
            try await captureUnits(window, output: output, recovery: recovery)
            NSApp.terminate(nil)
        } catch {
            FileHandle.standardError.write(Data("Native workflow capture failed: \(error)\n".utf8))
            exit(EXIT_FAILURE)
        }
    }

    private struct UnitFixture: Decodable {
        let unit: String
        let cases: [TimelineWorkflowScenario.UnitCase]
    }

    @MainActor
    private func captureUnits(_ window: NSWindow, output: URL, recovery: URL) async throws {
        guard let path = ProcessInfo.processInfo.environment["DAW_WORKFLOW_UNIT_FIXTURES"] else {
            throw CocoaError(.fileNoSuchFile)
        }
        let root = URL(filePath: path, directoryHint: .isDirectory)
        let fixtures = try JSONDecoder().decode([UnitFixture].self, from: Data(contentsOf: root.appending(path: "index.json")))
        for fixture in fixtures {
            let manifest = root.appending(path: fixture.unit).appending(path: "project.json")
            let playback = try TimelinePlayback(manifest: manifest, accessURL: nil, recoveryRoot: recovery)
            let project = try await playback.loadDocument()
            self.project = project
            self.playback = playback
            fixtureID = fixture.unit
            for unitCase in fixture.cases {
                guard project.tracks.contains(where: { $0.id == unitCase.track }) else {
                    throw TimelineAudioPreferences.Error(message: "Missing unit fixture track for \(unitCase.image)")
                }
                let workspace: TimelineWorkflowScenario.Workspace = unitCase.page == .effects ? .timeline : .instrument
                scenario = .init(workspace: workspace, catalog: workspace == .timeline ? .effects : .components,
                                 unitCase: unitCase)
                // Allow the production track selection and instrument page to settle.
                try await Task.sleep(for: .milliseconds(250))
                let url = output.appending(path: unitCase.image)
                try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                try save(window, to: url)
                print("SCREENSHOT \(unitCase.image)")
            }
        }
    }

    @MainActor
    private func addTrack(_ kind: String, using playback: TimelinePlayback) async throws {
        guard playback.editTracks(.init(operation: .add, kind: kind)) else {
            throw TimelineAudioPreferences.Error(message: "Could not queue the \(kind) fixture track.")
        }
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline {
            if let reply = playback.takeTrackMove() {
                if let error = reply.error { throw TimelineAudioPreferences.Error(message: error) }
                return
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        throw TimelineAudioPreferences.Error(message: "Timed out adding the \(kind) fixture track.")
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
