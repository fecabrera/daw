#if WORKFLOW_EVIDENCE
import AppKit
import SwiftUI

struct TimelineWorkflowScenario: Equatable {
    enum Workspace: String, CaseIterable { case timeline, instrument, mixer }

    let workspace: Workspace
    let catalog: TimelineCatalogKind
}

extension EnvironmentValues {
    @Entry var timelineWorkflowScenario: TimelineWorkflowScenario?
}

struct TimelineWorkflowEvidence: View {
    @State private var windowReference = WindowReference()
    @State private var project: TimelineProject?
    @State private var playback: TimelinePlayback?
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
            NSApp.terminate(nil)
        } catch {
            FileHandle.standardError.write(Data("Native workflow capture failed: \(error)\n".utf8))
            exit(EXIT_FAILURE)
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
