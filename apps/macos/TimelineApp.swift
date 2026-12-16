import AppKit
import SwiftUI
import UniformTypeIdentifiers

@MainActor
private final class TimelineAppDelegate: NSObject, NSApplicationDelegate {
    var requestQuit: (() -> Void)?
    var makeDockMenu: (() -> NSMenu?)?
    var openDockProject: ((URL) -> Void)?

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        makeDockMenu?()
    }

    @objc func selectDockProject(_ item: NSMenuItem) {
        guard let url = item.representedObject as? URL else { return }
        NSApp.activate()
        openDockProject?(url)
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let requestQuit else { return .terminateNow }
        Task { requestQuit() }
        return .terminateLater
    }
}

@main
struct TimelineApp: App {
    @NSApplicationDelegateAdaptor(TimelineAppDelegate.self) private var appDelegate
    init() {
#if !WORKFLOW_EVIDENCE
        timeline_plugins_dispatch_scan()
#endif
    }
    private struct LoadedProject {
        let timeline: TimelineProject
        let playback: TimelinePlayback
        var location: URL?
        var recovered = false
    }

    private struct TransportConfiguration: Equatable {
        let projectLoad: UUID
        let preferences: TimelineTransportPreferences
    }

    private struct RecentProject: Codable, Identifiable {
        let url: URL
        let name: String

        var id: URL { Self.manifest(at: url) }

        static func manifest(at url: URL) -> URL {
            url.hasDirectoryPath ? url.appending(path: "project.json", directoryHint: .notDirectory) : url
        }
    }

    private enum FileTransition: Equatable { case new, open, openRecent(URL), close, showRecovery, quit, installUpdate }
    private enum FileDialog: String, Identifiable {
        case projectSettings, saveName, export
        var id: Self { self }
    }

    @AppStorage("appearance") private var appearance = TimelineAppearance.system
    @AppStorage("accentColor") private var accent = TimelineAccent.system
    @AppStorage("timelineTheme") private var theme = TimelineTheme.native
    @AppStorage("timelineCustomTheme") private var customTheme = ""
    @AppStorage("recentProjects") private var savedRecentProjects = Data()
    @AppStorage("autoUpdate") private var autoUpdate = false
    @State private var updates = TimelineUpdates()
    @State private var themes = TimelineThemeCatalog()
    @AppStorage("pageFrameEnabled") private var pageFrameEnabled = TimelinePageFrame.Settings().enabled
    @AppStorage("pageFrameTinted") private var pageFrameTinted = TimelinePageFrame.Settings().tinted
    @AppStorage("pageFrameTintStrength") private var pageFrameTintStrength = TimelinePageFrame.Settings().tintStrength
    @AppStorage("pageFrameWidth") private var pageFrameWidth = TimelinePageFrame.Settings().width
    @AppStorage("pageFrameCorners") private var pageFrameCorners = TimelinePageFrame.Settings().corners
    @AppStorage("pageFrameFullScreen") private var pageFrameFullScreen = TimelinePageFrame.Settings().fullScreen
    @AppStorage("audioDevices") private var audioDevices = Data()
    @AppStorage("defaultSampleRate") private var sampleRate = 48_000
    @AppStorage("defaultBufferSize") private var bufferSize = 512
    @AppStorage("playbackSeek") private var seekMode = TimelineTransportPreferences.Seek.fast
    @AppStorage("playbackCache") private var seekCache = TimelineTransportPreferences.Cache.balanced
    @AppStorage("defaultStretchEngine") private var stretchEngine = TimelineTransportPreferences.Stretch.rubberBand
    @AppStorage("midiInputPreferences") private var savedMIDI = Data()
    @AppStorage("midiNoteSplit") private var midiNoteSplit = TimelineMIDIPreferences.NoteSplit.split
    @AppStorage("countInBars") private var countInBars = TimelineMIDIPreferences.CountIn.one
    @AppStorage("countInEnabled") private var countInEnabled = true
    @State private var separationPreferences = TimelineSeparationPreferences()
    @State private var separationReport: TimelineSeparationReport?
    @State private var midiStatus = TimelineMIDIPreferences.Status()
    @State private var capturing = false
    @State private var deferredSave = false
    @State private var afterTake: FileTransition?
    @State private var takeRetained = false
    @State private var recoveries: [TimelineRecording.Recovery] = []
    @State private var offeredRecovery = false
    @State private var recoveryDialog = false
    @State private var resolvingRecovery = false
    @State private var recoveryError: String?
    @State private var changingMIDI = false
    @State private var changingDevices = false
    @State private var openingProject = false
    @State private var project: LoadedProject?
    @State private var loadError: String?
    @State private var loading = false
    @State private var loadID = UUID()
    @State private var started = false
    @State private var fileDialog: FileDialog?
    @State private var dialogProject: TimelineProject?
    @State private var exportSelection: TimelineExportSelection?
    @State private var dialogExportSelection = TimelineExportSelection()
    @State private var exportSettings = TimelineExportSettings()
    @State private var exportReport: TimelineExportReport?
    @State private var displaySnapshot = TimelineDisplaySnapshot()
    @State private var pendingTransition: FileTransition?
    @State private var afterSave: FileTransition?
    @State private var documentUpdate: TimelineDocumentUpdate?
    @State private var documentActivity: String?
    @State private var documentExclusive = false
    @State private var choosingDestination = false
    @State private var documentNotice: String?
    @State private var sourceActionsReady = false
    @State private var sourceReport: TimelineSourceReport?
    @State private var sourceWarnings: [String] = []

    private var fileBusy: Bool { capturing || otherFileActivity }

    private var workspaceLocked: Bool { documentExclusive || exportReport != nil || separationReport != nil || sourceReport != nil }

    private var canMaintainSources: Bool { !fileBusy && !takeRetained && sourceActionsReady && project?.recovered == false }

    private var otherFileActivity: Bool {
        loading || changingDevices || changingMIDI || openingProject || choosingDestination || fileDialog != nil || documentActivity != nil
            || pendingTransition != nil || resolvingRecovery || exportReport != nil || separationReport != nil || sourceReport != nil
    }

    private var updateCanRestart: Bool {
        updates.status?.restart_pending == true && !otherFileActivity && !recoveryDialog && !takeRetained && loadError == nil
            && afterTake == nil && (!capturing || project?.playback.status.recording == true)
    }

    private var liveProject: TimelineProject? { documentUpdate?.reply.project ?? project?.timeline }

    private var recentProjects: [RecentProject] {
        (try? JSONDecoder().decode([RecentProject].self, from: savedRecentProjects)) ?? []
    }

    private var resolvedTheme: TimelineThemeCatalog.Entry? {
        themes.entry(customTheme.isEmpty ? theme.rawValue : customTheme) ?? themes.entry(theme.rawValue)
    }

    private var selectedPalette: TimelineTheme.Palette? {
        resolvedTheme.map { .init(colors: $0.colors) } ?? theme.palette
    }

    private var themeMode: TimelineAppearance? { resolvedTheme?.base.mode ?? theme.mode }

    private var transportPreferences: TimelineTransportPreferences {
        .init(seek: seekMode, cache: seekCache, integrated: stretchEngine == .integrated)
    }

    var body: some Scene {
#if WORKFLOW_EVIDENCE
        Window("SoundDesk (Native Preview)", id: "workflow-evidence") {
            TimelineWorkflowEvidence()
                .toolbar(removing: .title)
        }
        .windowToolbarStyle(.unified(showsTitle: false))
        .defaultSize(width: 1150, height: 700)
#else
        Window("SoundDesk (Native Preview)", id: "timeline") {
            Group {
                if let project {
                    TimelineView(project: project.timeline, playback: project.playback, accent: accent.color, theme: theme,
                                 documentUpdate: documentUpdate, documentActivity: documentActivity,
                                 documentExclusive: workspaceLocked, sourceOperationRunning: sourceReport != nil,
                                 sourceWarnings: sourceWarnings, sourceActionsAvailable: { sourceActionsReady = $0 },
                                 inputDevice: deviceSelection.inputDevice,
                                 midiConnected: midiStatus.connected, recordingChanged: recordingChanged,
                                 exportSelectionChanged: { exportSelection = $0 },
                                 displaySnapshot: displaySnapshot,
                                 recoveredProject: installRecoveredProject,
                                 separationAvailable: separationModels.configured
                                     && separationPreferences.checking == nil && !fileBusy,
                                 separateClip: { clip in Task { await separate(clip) } },
                                 loadBeatSample: { subtrack, url, clip in
                                     Task {
                                         guard !fileBusy, let playback = self.project?.playback else { return }
                                         let scoped = url?.startAccessingSecurityScopedResource() == true
                                         let result = await perform(.init(operation: .beatSample, path: url?.path,
                                                                          clip: clip, subtrack: subtrack),
                                                                    title: "Preparing sample…", exclusive: true)
                                         if scoped, let url {
                                             if result { playback.retainAudioAccess(url) }
                                             else { url.stopAccessingSecurityScopedResource() }
                                         }
                                     }
                                 }, loadLayerSample: { track, layer, url, clip, replace in
                                     Task {
                                         guard !fileBusy, let playback = self.project?.playback else { return }
                                         let scoped = url?.startAccessingSecurityScopedResource() == true
                                         let result = await perform(.init(operation: .layerSample, path: url?.path, clip: clip, track: track,
                                                                          layer: layer, replaceSource: replace),
                                                                    title: "Preparing sample…", exclusive: true)
                                         if scoped, let url {
                                             if result { playback.retainAudioAccess(url) }
                                             else { url.stopAccessingSecurityScopedResource() }
                                         }
                                     }
                                 })
                        .id(loadID)
                        .modifier(TimelinePageFrame(settings: pageFrameSelection.wrappedValue, accent: accent.color))
                        .disabled(workspaceLocked || loading)
                } else if loading {
                    ProgressView("Loading timeline…")
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .onChange(of: loadID) { sourceWarnings = [] }
            .frame(minWidth: 760, minHeight: 420)
            .toolbar(removing: .title)
            .onAppear {
                appDelegate.requestQuit = { request(.quit) }
                appDelegate.makeDockMenu = makeDockMenu
                appDelegate.openDockProject = {
                    if !recoveryDialog { request(.openRecent($0)) }
                }
            }
            .task {
                if !started {
                    started = true
                    timeline_plugins_scan(0)
                    await open(nil)
                }
            }
            .task {
                defer { project?.playback.setCacheInteraction(false) }
                while !Task.isCancelled {
                    if let playback = project?.playback {
                        playback.setCacheInteraction(NSApp.isActive && NSEvent.pressedMouseButtons != 0)
                        playback.pumpPlugins()
                    } else {
                        _ = timeline_plugins_pump(nil)
                    }
                    try? await Task.sleep(for: .milliseconds(16))
                }
            }
            .task { await separationPreferences.revalidate() }
            .task(id: autoUpdate) { updates.send(.poll, automatic: autoUpdate) }
            .task(id: updates.status?.busy == true) {
                while !Task.isCancelled, updates.status?.busy == true {
                    try? await Task.sleep(for: .milliseconds(200))
                    if !Task.isCancelled { updates.send(.poll, automatic: autoUpdate) }
                }
            }
            .onChange(of: updateCanRestart) { _, ready in
                guard ready else { return }
                updates.send(.consumeRestart)
                request(.installUpdate)
            }
            .task {
                if customTheme == "user.midnight" {
                    theme = .midnight
                    customTheme = ""
                }
                await themes.refresh()
            }
            .task(id: TransportConfiguration(projectLoad: loadID, preferences: transportPreferences)) {
                guard let playback = project?.playback else { return }
                let preferences = transportPreferences
                while !Task.isCancelled, !playback.configureTransport(preferences) {
                    try? await Task.sleep(for: .milliseconds(25))
                }
            }
            .task(id: loadID) {
                guard let playback = project?.playback else { return }
                while !Task.isCancelled {
                    if let status = playback.midiStatus {
                        if midiStatus != status { midiStatus = status }
                        if let missing = status.missingDevice, midiPreferences.device == missing, !changingMIDI {
                            var next = midiPreferences
                            next.device = nil
                            if let encoded = try? JSONEncoder().encode(next) { savedMIDI = encoded }
                        }
                    }
                    let retained = playback.status.recording_retained
                    if takeRetained != retained { takeRetained = retained }
                    let choices = playback.recordingRecoveries()
                    if recoveries != choices { recoveries = choices }
                    if !offeredRecovery, !choices.isEmpty, !fileBusy,
                       !playback.status.project_modified, !takeRetained {
                        offeredRecovery = true
                        recoveryDialog = true
                    }
                    if let reply = playback.takeRecoveryReply() {
                        await finishRecovery(reply, using: playback)
                    }
                    try? await Task.sleep(for: .milliseconds(90))
                }
            }
            .fileImporter(isPresented: $openingProject, allowedContentTypes: [.json, .folder]) { result in
                switch result {
                case .success(let url):
                    Task { await open(url) }
                case .failure(let error):
                    loadError = error.localizedDescription
                }
            }
            .sheet(isPresented: $recoveryDialog) {
                TimelineRecoveryDialog(entries: recoveries, busy: resolvingRecovery, error: recoveryError,
                                       resolve: resolveRecovery, close: { recoveryDialog = false })
                    .tint(accent.color)
            }
            .sheet(item: $separationReport) { report in
                if let playback = project?.playback {
                    TimelineSeparationStatus(report: report, progress: { playback.separationProgress }, cancel: {
                        report.cancelling = true
                        playback.cancelSeparation()
                    }, close: { separationReport = nil })
                    .tint(accent.color)
                }
            }
            .sheet(item: $fileDialog) { dialog in
                if let liveProject = dialogProject {
                    switch dialog {
                    case .projectSettings:
                        TimelineProjectSettingsDialog(project: liveProject, location: project?.location,
                                                      frameTint: pageFrameEnabled ? pageFrameSelection.wrappedValue.tint(using: accent.color) : nil,
                                                      apply: { request in
                            fileDialog = nil
                            Task { await perform(request, title: "Applying project settings…", exclusive: true) }
                        }, cancel: cancelFileDialog)
                        .tint(accent.color)
                    case .saveName:
                        TimelineSaveNameDialog(complete: { name in
                            fileDialog = nil
                            Task { await chooseSaveFolder(name: name) }
                        }, cancel: cancelFileDialog, name: liveProject.name)
                        .tint(accent.color)
                    case .export:
                        TimelineExportDialog(project: liveProject, settings: exportSettings,
                                             bounds: dialogExportSelection.bounds(in: liveProject), submit: { settings, options in
                            fileDialog = nil
                            choosingDestination = true
                            Task { await chooseExport(options, settings: settings, name: liveProject.name) }
                        }, cancel: cancelFileDialog)
                        .tint(accent.color)
                    }
                }
            }
            .sheet(item: $exportReport) { report in
                TimelineExportStatus(report: report, progress: { project?.playback.exportProgress ?? -1 },
                                     close: { exportReport = nil })
                    .tint(accent.color)
            }
            .sheet(item: $sourceReport) { report in
                TimelineSourceStatus(report: report, cancel: {
                    report.cancelling = true
                    _ = project?.playback.cancelSourceOperation()
                }, close: { sourceReport = nil })
                .tint(accent.color)
            }
            .alert("Save changes before continuing?", isPresented: Binding(
                get: { pendingTransition != nil }, set: { if !$0 { pendingTransition = nil } }
            ), presenting: pendingTransition) { action in
                Button("Save") {
                    pendingTransition = nil
                    save(after: action)
                }
                Button("Don’t Save", role: .destructive) {
                    pendingTransition = nil
                    complete(action)
                }
                Button("Cancel", role: .cancel) {
                    if action == .quit { NSApp.reply(toApplicationShouldTerminate: false) }
                    pendingTransition = nil
                }
            } message: { _ in Text(liveProject?.name ?? "Untitled") }
            .alert("Project Error", isPresented: Binding(
                get: { loadError != nil },
                set: { if !$0 { loadError = nil } }
            )) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(loadError ?? "")
            }
            .alert("Project", isPresented: Binding(
                get: { documentNotice != nil }, set: { if !$0 { documentNotice = nil } }
            )) {
                Button("OK", role: .cancel) {}
            } message: { Text(documentNotice ?? "") }
            .tint(accent.color)
            .environment(\.timelineThemePalette, selectedPalette)
            .preferredColorScheme((themeMode ?? appearance).colorScheme)
        }
        .windowToolbarStyle(.unified(showsTitle: false))
        .defaultSize(width: 1150, height: 700)
        .commands {
            TimelineEditMenus()
            CommandGroup(replacing: .appInfo) {
                Button("About SoundDesk (Native Preview)") {
                    NSApp.orderFrontStandardAboutPanel(options: [.version: ""])
                }
            }
            CommandGroup(after: .toolbar) {
                Toggle("Page Frame", isOn: $pageFrameEnabled)
                    .keyboardShortcut("f", modifiers: [.option, .command])
            }
            CommandGroup(replacing: .newItem) {
                Button("New project") { request(.new) }.keyboardShortcut("n").disabled(otherFileActivity)
                Button("Open…") { request(.open) }.keyboardShortcut("o").disabled(otherFileActivity)
                Menu("Open recent") {
                    ForEach(recentProjects) { project in
                        Button(project.name) { request(.openRecent(project.url)) }
                            .help(project.url.path)
                    }
                }.disabled(otherFileActivity || recentProjects.isEmpty)
                Divider()
                Button("Save") { save() }.keyboardShortcut("s").disabled(otherFileActivity || project == nil)
                Button("Save as…") { showFileDialog(.saveName) }
                    .keyboardShortcut("s", modifiers: [.command, .shift]).disabled(fileBusy || project == nil)
                Divider()
                Button("Export…") { showFileDialog(.export) }
                    .keyboardShortcut("e", modifiers: [.command, .shift]).disabled(fileBusy || exportSelection == nil)
                Divider()
                Menu("Project") {
                    Button("Settings") { showFileDialog(.projectSettings) }
                    Button("Project Recovery…") { request(.showRecovery) }
                        .disabled(recoveries.isEmpty || takeRetained)
                    Divider()
                    Button("Collect sources") {
                        Task { await maintainSources(collecting: true) }
                    }.disabled(!canMaintainSources || project?.location == nil)
                    Button("Clean up sources") {
                        Task { await maintainSources(collecting: false) }
                    }.disabled(!canMaintainSources)
                }.disabled(fileBusy || project == nil)
                Divider()
                Button("Close project") { request(.close) }
                    .keyboardShortcut("w").disabled(otherFileActivity || project == nil)
            }
            CommandGroup(replacing: .saveItem) {}
            CommandGroup(replacing: .importExport) {}
        }
        Settings {
            TimelineSettings(appearance: appearanceSelection, accent: $accent, theme: themeSelection,
                             themes: themes, themeFallback: theme.label,
                             quality: qualitySelection, pageFrame: pageFrameSelection,
                             seekMode: $seekMode, seekCache: $seekCache, stretchEngine: $stretchEngine,
                             midiNoteSplit: $midiNoteSplit, countInBars: $countInBars, countInEnabled: $countInEnabled,
                             devices: deviceSelection, applyDevices: applyDevices,
                             midi: midiPreferences, midiStatus: midiStatus, midiAvailable: project != nil && !loading,
                             applyMIDI: applyMIDI, refreshMIDI: { project?.playback.refreshMIDIDevices() == true },
                             panicMIDI: { project?.playback.panicMIDI() }, recording: capturing,
                             takeRetained: takeRetained, recoveries: recoveries,
                             retryTake: { project?.playback.retryTake() == true },
                             showRecovery: { request(.showRecovery) }, separationPreferences: separationPreferences,
                             separating: separationReport?.finished == false,
                             autoUpdate: $autoUpdate, updates: updates, restartToUpdate: { request(.installUpdate) })
                .tint(accent.color)
                .preferredColorScheme((themeMode ?? appearance).colorScheme)
        }
        .windowResizability(.contentSize)
#endif
    }

    private var separationModels: TimelineSeparationModels {
        separationPreferences.models
    }

    private func separate(_ clip: UUID) async {
        guard !fileBusy, separationPreferences.checking == nil, separationModels.configured,
              let playback = project?.playback, let sampleRate = liveProject?.sampleRateHz else { return }
        let report = TimelineSeparationReport(sampleRate: sampleRate, models: Array(separationPreferences.details.values))
        separationReport = report
        documentActivity = "Separating stems…"
        documentExclusive = true
        defer {
            report.finished = true
            documentExclusive = false
            documentActivity = nil
        }
        do {
            let reply = try await playback.document(.init(operation: .separate, clip: clip, models: separationModels))
            applyDocumentReply(reply)
            report.stemNames = reply.stemNames ?? []
            report.warnings = reply.warnings ?? []
            if !report.cancelling, !report.stemNames.isEmpty, report.warnings.isEmpty {
                separationReport = nil
            }
        } catch {
            if !report.cancelling { report.error = error.localizedDescription }
        }
    }

    private var appearanceSelection: Binding<TimelineAppearance> {
        Binding(get: { themeMode ?? appearance }, set: { mode in
            appearance = mode
            if let themeMode, themeMode != mode {
                customTheme = ""
                theme = .native
            }
        })
    }

    private var themeSelection: Binding<String> {
        Binding(get: { customTheme.isEmpty ? theme.rawValue : customTheme }, set: { id in
            if let choice = TimelineTheme(rawValue: id) {
                theme = choice
                customTheme = ""
                if let mode = choice.mode { appearance = mode }
            } else if themes.entry(id) != nil {
                customTheme = id
            }
        })
    }

    private var pageFrameSelection: Binding<TimelinePageFrame.Settings> {
        Binding(get: {
            TimelinePageFrame.Settings(enabled: pageFrameEnabled, tinted: pageFrameTinted,
                                       tintStrength: pageFrameTintStrength, width: pageFrameWidth,
                                       corners: pageFrameCorners, fullScreen: pageFrameFullScreen)
        }, set: { frame in
            pageFrameEnabled = frame.enabled
            pageFrameTinted = frame.tinted
            pageFrameTintStrength = frame.tintStrength
            pageFrameWidth = frame.width
            pageFrameCorners = frame.corners
            pageFrameFullScreen = frame.fullScreen
        })
    }

    private var deviceSelection: TimelineAudioPreferences {
        (try? JSONDecoder().decode(TimelineAudioPreferences.self, from: audioDevices)) ?? .init()
    }

    private var midiPreferences: TimelineMIDIPreferences {
        (try? JSONDecoder().decode(TimelineMIDIPreferences.self, from: savedMIDI)) ?? .init()
    }

    private func applyMIDI(_ preferences: TimelineMIDIPreferences) async throws {
        guard !loading, !changingMIDI, let playback = project?.playback else {
            throw TimelineAudioPreferences.Error(message: "Wait for the current MIDI or project change to finish.")
        }
        changingMIDI = true
        defer { changingMIDI = false }
        let reply = try await playback.setMIDI(preferences)
        savedMIDI = try JSONEncoder().encode(reply.preferences)
        if let error = reply.error { throw TimelineAudioPreferences.Error(message: error) }
    }

    private var qualityDefaults: TimelineAudioPreferences.Quality {
        TimelineAudioPreferences.Quality(sampleRateHz: UInt32(exactly: sampleRate) ?? 48_000,
                                         bufferSizeFrames: UInt32(exactly: bufferSize) ?? 512)
    }

    private var qualitySelection: Binding<TimelineAudioPreferences.Quality> {
        Binding(get: { qualityDefaults }, set: { quality in
            sampleRate = Int(quality.sampleRateHz)
            bufferSize = Int(quality.bufferSizeFrames)
        })
    }

    private func applyDevices(_ devices: TimelineAudioPreferences) async throws {
        guard !loading, !changingDevices, !capturing else {
            throw TimelineAudioPreferences.Error(message: "Wait for the current audio change to finish.")
        }
        changingDevices = true
        defer { changingDevices = false }
        let saved = try JSONEncoder().encode(devices)
        try await project?.playback.setDevices(devices)
        audioDevices = saved
    }

    private func request(_ action: FileTransition) {
        guard !otherFileActivity else {
            if action == .quit { NSApp.reply(toApplicationShouldTerminate: false) }
            return
        }
        if action == .quit { recoveryDialog = false }
        if let playback = project?.playback, playback.status.recording {
            afterTake = action
            if !playback.status.recording_finalizing,
               !playback.record(.init(selected: nil, armed: [], inputRoutes: [], countInBars: 0)) {
                afterTake = nil
                if action == .quit { NSApp.reply(toApplicationShouldTerminate: false) }
                loadError = "The recording worker could not finish the take."
            }
            return
        }
        guard !capturing else {
            if action == .quit { NSApp.reply(toApplicationShouldTerminate: false) }
            return
        }
        if project?.playback.status.project_modified == true { pendingTransition = action }
        else { complete(action) }
    }

    private func makeDockMenu() -> NSMenu? {
        let entries = recentProjects
        let menu = NSMenu()
        let recent = NSMenuItem(title: "Open recent", action: nil, keyEquivalent: "")
        let projects = NSMenu(title: recent.title)
        menu.autoenablesItems = false
        projects.autoenablesItems = false
        recent.isEnabled = !entries.isEmpty && !otherFileActivity && !recoveryDialog
        for project in entries {
            let item = NSMenuItem(title: project.name, action: #selector(TimelineAppDelegate.selectDockProject(_:)),
                                  keyEquivalent: "")
            item.target = appDelegate
            item.representedObject = project.url
            item.toolTip = project.id.path
            projects.addItem(item)
        }
        menu.addItem(recent)
        if !entries.isEmpty { menu.setSubmenu(projects, for: recent) }
        return menu
    }

    private func complete(_ action: FileTransition) {
        switch action {
        case .new, .close: Task { await open(nil) }
        case .open: openingProject = true
        case .openRecent(let url): Task { await open(url) }
        case .showRecovery:
            recoveryError = nil
            recoveryDialog = true
        case .quit:
            Task {
                if autoUpdate, let error = updates.install(restart: false) {
                    NSApp.reply(toApplicationShouldTerminate: false)
                    loadError = error
                    return
                }
                await finishTermination()
                NSApp.reply(toApplicationShouldTerminate: true)
            }
        case .installUpdate:
            if let error = updates.install(restart: true) {
                loadError = error
                return
            }
            Task {
                await finishTermination()
                appDelegate.requestQuit = nil
                NSApp.terminate(nil)
            }
        }
    }

    private func finishTermination() async {
        await separationPreferences.finishForTermination()
        await project?.playback.closeRecoveryStorage()
    }

    private func cancelFileDialog() {
        fileDialog = nil
        finishSave(false)
    }

    private func showFileDialog(_ dialog: FileDialog) {
        guard let playback = project?.playback else { return }
        if dialog == .export {
            guard let exportSelection else { return }
            dialogExportSelection = exportSelection
        }
        choosingDestination = true
        Task {
            defer { choosingDestination = false }
            do {
                let snapshot = try await playback.loadDocument()
                if dialog == .export, snapshot.lastFrame == 0 {
                    loadError = "Cannot export a project with no clips."
                    return
                }
                dialogProject = snapshot
                fileDialog = dialog
            } catch {
                finishSave(false)
                loadError = error.localizedDescription
            }
        }
    }

    private func recordingChanged(_ active: Bool) {
        capturing = active
        guard !active else { return }
        if let action = afterTake {
            afterTake = nil
            deferredSave = false
            if project?.playback.status.recording_retained == true {
                if action == .quit { NSApp.reply(toApplicationShouldTerminate: false) }
                loadError = "Retry the retained take before leaving the project."
            } else {
                request(action)
            }
        } else if deferredSave {
            deferredSave = false
            if project?.playback.status.recording_retained == true {
                loadError = "Retry the retained take before saving the project."
            } else {
                save()
            }
        }
    }

    private func resolveRecovery(_ id: UUID, action: TimelineRecording.RecoveryAction) {
        guard !resolvingRecovery else { return }
        recoveryError = nil
        if project?.playback.resolveRecovery(id, action: action) == true {
            resolvingRecovery = true
        } else {
            recoveryError = "The recovery worker is unavailable."
        }
    }

    private func finishRecovery(_ reply: TimelineRecording.RecoveryReply, using playback: TimelinePlayback) async {
        defer { resolvingRecovery = false }
        if let error = reply.error {
            recoveryError = error
            return
        }
        recoveries = playback.recordingRecoveries()
        guard reply.opened else {
            if recoveries.isEmpty { recoveryDialog = false }
            return
        }
        do {
            let timeline = try await playback.loadDocument()
            let folder = reply.folder.map { URL(filePath: $0, directoryHint: .isDirectory) }
            project = LoadedProject(timeline: timeline, playback: playback, location: folder, recovered: folder == nil)
            documentUpdate = nil
            recoveryDialog = false
            loadID = UUID()
            if let warnings = reply.warnings, !warnings.isEmpty { documentNotice = warnings.joined(separator: "\n") }
        } catch {
            recoveryError = error.localizedDescription
        }
    }

    private func installRecoveredProject(_ timeline: TimelineProject, _ folder: String?) {
        guard let playback = project?.playback else { return }
        documentUpdate = nil
        sourceWarnings = []
        project = LoadedProject(timeline: timeline, playback: playback,
                                location: folder.map { URL(filePath: $0, directoryHint: .isDirectory) }, recovered: folder == nil)
    }

    private func save(after transition: FileTransition? = nil) {
        guard let project else { return }
        if capturing || project.playback.status.recording {
            deferredSave = true
            return
        }
        afterSave = transition
        if project.location != nil {
            Task {
                let saved = await perform(.init(operation: .save, display: displaySnapshot.display), title: "Saving project…",
                                          exclusive: transition != nil)
                finishSave(saved)
            }
        } else {
            showFileDialog(.saveName)
        }
    }

    private func finishSave(_ saved: Bool) {
        let transition = afterSave
        afterSave = nil
        if saved, let transition { complete(transition) }
        else if transition == .quit { NSApp.reply(toApplicationShouldTerminate: false) }
    }

    private func chooseSaveFolder(name: String) async {
        choosingDestination = true
        let picker = NSOpenPanel()
        picker.title = "Choose a Parent Folder"
        picker.prompt = "Choose"
        picker.canChooseFiles = false
        picker.canChooseDirectories = true
        picker.canCreateDirectories = true
        let response = await picker.begin()
        choosingDestination = false
        guard response == .OK, let parent = picker.url, let playback = project?.playback else {
            finishSave(false)
            return
        }
        documentActivity = "Saving project…"
        documentExclusive = true
        do {
            let reply = try await playback.saveAs(parent: parent, name: name, display: displaySnapshot.display)
            applyDocumentReply(reply)
            documentActivity = nil
            documentExclusive = false
            finishSave(true)
        } catch {
            documentActivity = nil
            documentExclusive = false
            loadError = error.localizedDescription
            finishSave(false)
        }
    }

    private func chooseExport(_ options: TimelineExportOptions, settings: TimelineExportSettings, name: String) async {
        let picker = NSSavePanel()
        picker.title = "Export Audio"
        picker.prompt = "Export"
        picker.nameFieldStringValue = name
        picker.allowedContentTypes = [options.fileType]
        let response = await picker.begin()
        choosingDestination = false
        guard response == .OK, let url = picker.url, let playback = project?.playback else { return }
        exportSettings = settings
        exportReport = TimelineExportReport(url: url, options: options)
        documentActivity = "Exporting audio…"
        documentExclusive = true
        let scoped = url.startAccessingSecurityScopedResource()
        defer {
            if scoped { url.stopAccessingSecurityScopedResource() }
            documentActivity = nil
            documentExclusive = false
            exportReport?.finished = true
        }
        let overwrite = FileManager.default.fileExists(atPath: url.path)
        do {
            let reply = try await playback.document(.init(operation: .export, path: url.path,
                                                          overwrite: overwrite, options: options))
            exportReport?.warnings = reply.warnings ?? []
        } catch {
            exportReport?.error = error.localizedDescription
        }
    }

    @discardableResult
    private func perform(_ request: TimelineDocumentRequest, title: String, exclusive: Bool = false) async -> Bool {
        guard let playback = project?.playback, documentActivity == nil else { return false }
        sourceWarnings = []
        documentActivity = title
        documentExclusive = exclusive
        defer {
            documentActivity = nil
            documentExclusive = false
        }
        do {
            applyDocumentReply(try await playback.document(request))
            return true
        } catch {
            loadError = error.localizedDescription
            return false
        }
    }

    private func maintainSources(collecting: Bool) async {
        guard canMaintainSources, let project, !collecting || project.location != nil else { return }
        let report = TimelineSourceReport(collecting: collecting)
        sourceWarnings = []
        sourceReport = report
        documentActivity = collecting ? "Collecting sources…" : "Cleaning up sources…"
        defer { documentActivity = nil }
        do {
            let request = TimelineDocumentRequest(operation: collecting ? .collect : .cleanup,
                                                  display: collecting ? displaySnapshot.display : nil)
            let reply = try await project.playback.document(request) { progress in
                if report.cancelling {
                    _ = project.playback.cancelSourceOperation()
                } else if report.progress != progress {
                    report.progress = progress
                }
            }
            applyDocumentReply(reply)
            sourceWarnings = reply.warnings ?? []
            sourceReport = nil
        } catch {
            report.error = error.localizedDescription
        }
    }

    private func applyDocumentReply(_ reply: TimelineDocumentReply) {
        if let folder = reply.folder {
            project?.location = URL(filePath: folder, directoryHint: .isDirectory)
            project?.recovered = false
        }
        if reply.project != nil { documentUpdate = TimelineDocumentUpdate(reply: reply) }
        if let notice = reply.message, !notice.isEmpty, afterSave == nil { documentNotice = notice }
    }

    private func open(_ url: URL?) async {
        guard !loading, !changingDevices, !changingMIDI else { return }
        loading = true
        defer { loading = false }
        do {
            let manifest = url.map { RecentProject.manifest(at: $0) }
            let playback = try TimelinePlayback(manifest: manifest, accessURL: url,
                                                devices: deviceSelection, demoQuality: url == nil ? qualityDefaults : nil,
                                                midi: midiPreferences, transport: transportPreferences)
            let timeline = try await playback.loadDocument()
            midiStatus = playback.midiStatus ?? .init()
            recoveries = []
            takeRetained = false
            documentUpdate = nil
            project = LoadedProject(timeline: timeline, playback: playback,
                                    location: manifest?.deletingLastPathComponent())
            loadID = UUID()
            if let url, let manifest {
                var projects = recentProjects.filter { $0.id != manifest }
                projects.insert(RecentProject(url: url, name: timeline.name), at: 0)
                if let encoded = try? JSONEncoder().encode(Array(projects.prefix(5))) {
                    savedRecentProjects = encoded
                }
            }
        } catch {
            loadError = error.localizedDescription
        }
    }
}

enum TimelineTrackCommand: String {
    case addAudio = "Add audio track"
    case addMIDI = "Add MIDI track"
    case addBeat = "Add beat track"
    case addGroup = "Add group"
    case addReturn = "Add Return"
    case addSubtrack = "Add subtrack"
    case rename = "Rename"
    case duplicate = "Duplicate"
    case bounce = "Bounce"
    case group = "Group"
    case ungroup = "Ungroup"
    case mute = "Mute"
    case solo = "Solo"
    case delete = "Delete"

    var shortcut: KeyboardShortcut? {
        switch self {
        case .rename: KeyboardShortcut("r")
        case .duplicate: KeyboardShortcut("d")
        case .bounce: KeyboardShortcut("b", modifiers: [.command, .shift])
        case .group: KeyboardShortcut("g")
        case .ungroup: KeyboardShortcut("g", modifiers: [.command, .shift])
        case .mute: KeyboardShortcut("m", modifiers: [])
        case .solo: KeyboardShortcut("s", modifiers: [])
        case .delete: KeyboardShortcut(.delete)
        default: nil
        }
    }
}

struct TimelineCommandContext {
    let canPerform: (TimelineTrackCommand) -> Bool
    let perform: (TimelineTrackCommand) -> Void
    let clipLabel: (TimelineClipCommand) -> String
    let canPerformClip: (TimelineClipCommand) -> Bool
    let performClip: (TimelineClipCommand) -> Void
    let edit: TimelineEditTarget
    let playTitle: String
    let recordTitle: String
    let canPerformTransport: (TimelineTransportCommand) -> Bool
    let performTransport: (TimelineTransportCommand) -> Void
    let loop: Binding<Bool>
    let metronome: Binding<Bool>
    let countIn: Binding<Bool>
    let showTimeline: () -> Void
    let showInstrument: () -> Void
    let showMixer: () -> Void
    let panelsEnabled: Bool
    let memoryDetails: (() -> Void)?
    let catalog: (TimelineCatalogKind) -> Binding<Bool>
    let clipSettings: Binding<Bool>?
    let trackMixer: Binding<Bool>?
    let effectsLane: Binding<Bool>
    let timelineEditor: Binding<Bool>?
    let arrangementVisibility: TimelineArrangementVisibility?
    let effects: TimelineEffectsMenuContext?
    let mixerReturns: Binding<Bool>?
    let mixerMaster: Binding<Bool>?
    let canUndo: Bool
    let canRedo: Bool
    let history: (_ redo: Bool) -> Void
}

struct TimelineEffectsMenuContext {
    let catalog: [TimelineCatalogLibrary.Folder]
    let add: (String) -> Void
    let setCollapsed: ((Bool) -> Void)?
    let lane: Binding<Bool>?
}

extension FocusedValues {
    @Entry var timelineCommands: TimelineCommandContext?
}

private struct TimelineEditMenus: Commands {
    @FocusedValue(\.timelineCommands) private var commands
    @FocusedValue(\.timelineFocusedEditTarget) private var focusedEditTarget
    @FocusedValue(\.timelineTextEditing) private var textEditing

    var body: some Commands {
        CommandGroup(after: .toolbar) {
            Button("Timeline") { commands?.showTimeline() }
                .keyboardShortcut("1")
                .disabled(commands == nil || textEditing == true)
            Button("Instrument") { commands?.showInstrument() }
                .keyboardShortcut("2")
                .disabled(commands == nil || textEditing == true)
            Button("Mixer") { commands?.showMixer() }
                .keyboardShortcut("3")
                .disabled(commands == nil || textEditing == true)
            Divider()
            panel("Effects Catalog", commands?.catalog(.effects))
            panel("Components", commands?.catalog(.components))
            panel("Chords", commands?.catalog(.chords))
            panel("Sources", commands?.catalog(.sources))
            panel("Clip Options", commands?.clipSettings)
            panel("Track Mixer", commands?.trackMixer)
            panel("Effects Lane", commands?.effectsLane)
            panel("Timeline Editor", commands?.timelineEditor)
            if let visibility = commands?.arrangementVisibility {
                Menu("Arrangement Lanes") { TimelineArrangementVisibilityItems(visibility: visibility) }
                    .disabled(commands?.panelsEnabled != true || textEditing == true)
            }
            panel("Return Tracks", commands?.mixerReturns)
            panel("Master Track", commands?.mixerMaster)
            Divider()
            Button("Memory Details…") { commands?.memoryDetails?() }.disabled(commands?.memoryDetails == nil)
        }
        CommandMenu("Track") {
            trackButton(.addAudio)
            trackButton(.addMIDI)
            trackButton(.addBeat)
            Divider()
            trackButton(.addGroup)
            trackButton(.addReturn)
            trackButton(.addSubtrack)
            Divider()
            trackButton(.rename)
            trackButton(.duplicate)
            trackButton(.bounce)
            Divider()
            trackButton(.group)
            trackButton(.ungroup)
            Divider()
            trackButton(.mute)
            trackButton(.solo)
            Divider()
            trackButton(.delete)
        }
        CommandMenu("Clip") {
            TimelineClipMenuItems(context: false, label: { commands?.clipLabel($0) ?? $0.label },
                                  enabled: { textEditing != true && commands?.canPerformClip($0) == true },
                                  perform: { commands?.performClip($0) })
        }
        CommandMenu("Effects") {
            Menu("Add") {
                ForEach(commands?.effects?.catalog ?? []) { folder in
                    Menu(folder.name) {
                        ForEach(folder.entries) { entry in
                            Button(entry.name) { commands?.effects?.add(entry.id) }
                        }
                    }
                    .disabled(folder.entries.isEmpty)
                }
            }
            .disabled(commands?.effects == nil || textEditing == true)
            Divider()
            Button("Expand All") { commands?.effects?.setCollapsed?(false) }
                .disabled(commands?.effects?.setCollapsed == nil || textEditing == true)
            Button("Collapse All") { commands?.effects?.setCollapsed?(true) }
                .disabled(commands?.effects?.setCollapsed == nil || textEditing == true)
            if let lane = commands?.effects?.lane {
                Divider()
                Button(lane.wrappedValue ? "Hide Effects Lane" : "Show Effects Lane") { lane.wrappedValue.toggle() }
                    .disabled(textEditing == true)
            }
        }
        CommandMenu("Transport") {
            transportButton(.play, title: commands?.playTitle ?? "Play")
            transportButton(.stop, title: "Stop")
            transportToggle(.loop, title: "Loop", value: commands?.loop)
                .keyboardShortcut("l")
            transportButton(.record, title: commands?.recordTitle ?? "Record")
            Divider()
            transportToggle(.metronome, title: "Metronome", value: commands?.metronome)
            transportToggle(.countIn, title: "Count-in", value: commands?.countIn)
            Divider()
            transportButton(.panic, title: "Panic")
        }
        CommandGroup(replacing: .undoRedo) {
            Button("Undo") { changeHistory(redo: false) }
                .keyboardShortcut("z")
                .disabled(textEditing != true && commands?.canUndo != true)
            Button("Redo") { changeHistory(redo: true) }
                .keyboardShortcut("z", modifiers: [.command, .shift])
                .disabled(textEditing != true && commands?.canRedo != true)
        }
        CommandGroup(replacing: .pasteboard) {
            ForEach(TimelineEditAction.clipboard) { editButton($0) }
            Divider()
            editButton(.selectAll)
        }
    }

    private var editTarget: TimelineEditTarget? {
        TimelineEditTarget.active(text: NSApp.keyWindow?.firstResponder as? NSTextView,
                                  focused: focusedEditTarget, workspace: commands?.edit)
    }

    private func editButton(_ action: TimelineEditAction) -> some View {
        Button(action.rawValue) {
            if let event = NSApp.currentEvent, event.type == .keyDown,
               event.isARepeat || NSEvent.pressedMouseButtons != 0 { return }
            TimelinePasteboard.shared.refresh()
            if let target = editTarget, target.canPerform(action) { target.perform(action) }
            TimelinePasteboard.shared.refresh()
        }
        .keyboardShortcut(action.shortcut)
        .disabled(editTarget?.canPerform(action) != true)
    }

    private func panel(_ label: String, _ binding: Binding<Bool>?) -> some View {
        Toggle(label, isOn: binding ?? .constant(false))
            .disabled(binding == nil || commands?.panelsEnabled != true)
    }

    private func trackButton(_ action: TimelineTrackCommand) -> some View {
        Button(action.rawValue) { commands?.perform(action) }
            .keyboardShortcut(action.shortcut)
            .disabled(textEditing == true || commands?.canPerform(action) != true)
    }

    private func transportButton(_ action: TimelineTransportCommand, title: String) -> some View {
        Button(title) { commands?.performTransport(action) }
            .disabled(textEditing == true || commands?.canPerformTransport(action) != true)
    }

    private func transportToggle(_ action: TimelineTransportCommand,
                                 title: String, value: Binding<Bool>?) -> some View {
        Toggle(title, isOn: value ?? .constant(false))
            .disabled(textEditing == true || commands?.canPerformTransport(action) != true)
    }

    private func changeHistory(redo: Bool) {
        if let field = NSApp.keyWindow?.firstResponder as? NSTextView {
            if redo { field.undoManager?.redo() } else { field.undoManager?.undo() }
        } else {
            commands?.history(redo)
        }
    }
}
