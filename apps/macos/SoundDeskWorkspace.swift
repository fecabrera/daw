#if os(macOS)
import AppKit
#else
import UIKit
#endif
import AVFoundation
import SwiftUI
import UniformTypeIdentifiers

/// Equal render inputs can preserve a subtree while its own observations stay
/// live. Without a key, install the new bindings even if the values look equal.
struct StablePreview<Value: Equatable & Sendable, Content: View>: View, Equatable {
    private final class Update: Sendable {}
    private let update: Update?
    private let value: Value?
    private let content: () -> Content

    init(value: Value?, @ViewBuilder content: @escaping () -> Content) {
        self.value = value
        self.content = content
        update = value == nil ? Update() : nil
    }

    nonisolated static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.update === rhs.update && lhs.value == rhs.value
    }

    var body: some View { content() }
}

#if os(macOS)
/// Give a row of buttons its own SwiftUI layout graph. The Timeline owns
/// scrolling and hit geometry, so the buttons never resize the lane.
private struct TimelineClipHost<Content: View>: NSViewRepresentable {
    @ViewBuilder let content: () -> Content

    struct Root: View {
        let environment: EnvironmentValues
        let buttons: () -> Content

        var body: some View {
            SoundDeskLiveView(content: buttons)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .environment(\.self, environment)
        }
    }

    func makeNSView(context: Context) -> NSHostingView<Root> {
        let view = NSHostingView(rootView: Root(environment: context.environment, buttons: content))
        view.sizingOptions = []
        return view
    }

    func updateNSView(_ view: NSHostingView<Root>, context: Context) {
        view.rootView = Root(environment: context.environment, buttons: content)
    }
}
#endif

#if WORKFLOW_EVIDENCE || (os(iOS) && targetEnvironment(simulator))
enum TimelineGroupGutterStage: Equatable {
    case prepare, hold, outside, enter, leave, finish
}
#endif

@MainActor @Observable
private final class SoundDeskPlaybackReadings {
    var frame: UInt64 = 0
    var tracks: [UUID: SoundDeskPlayback.Levels] = [:]
    var layers: [UUID: SoundDeskPlayback.Levels] = [:]
    var instrumentDisplay = InstrumentDisplay()
    var instrumentPlots: [UUID: SoundDeskPlayback.InstrumentPlotPosition] = [:]
    var master = SoundDeskPlayback.Levels()
    let recording = RecordingReadings()
    @ObservationIgnored var trackMeterIDs: Set<UUID> = []
    @ObservationIgnored var timelineFollow = TimelinePlayheadFollow()
}

@MainActor
private final class BeatEditorDropGeometry {
    var rows: [UUID: CGRect] = [:]
}

@MainActor
private final class WorkspaceInputGeometry {
    var clipDropRoot = CGRect.zero
    var height: CGFloat = 1
    var verticalScrollLimit: CGFloat = 0
#if os(macOS)
    enum TrackClick: Equatable {
        case header(SoundDeskProject.Row.ID)
        case lane(SoundDeskProject.Row.ID)
        case clip(UUID)
    }

    var trackClicks = PointerClickSequence<TrackClick>()
    var pane = CGRect.zero
#endif
}

#if os(macOS)
/// Keep the workspace hierarchy inside one native toolbar view.
private struct WorkspaceToolbarControls<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View { AnyView(content()) }
}

@MainActor
private final class InstrumentTabDropArea {
    weak var view: NSView?

    func contains(_ event: NSEvent) -> Bool {
        guard let view, let window = view.window, event.windowNumber == window.windowNumber,
              !view.isHiddenOrHasHiddenAncestor else { return false }
        let button = view.bounds.intersection(view.visibleRect)
        return button.contains(view.convert(event.locationInWindow, from: nil))
    }
}

private struct InstrumentTabDropProbe: NSViewRepresentable {
    let area: InstrumentTabDropArea

    func makeNSView(context: Context) -> NSView {
        let view = Probe()
        area.view = view
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {}

    private final class Probe: NSView {
        override func hitTest(_ point: NSPoint) -> NSView? { nil }
    }
}
#else
@MainActor
private final class InstrumentTabDropArea {
    var frame = CGRect.null
    func contains(_ point: CGPoint) -> Bool { frame.contains(point) }
}
private struct InstrumentTabDropProbe: View {
    let area: InstrumentTabDropArea
    var body: some View {
        Color.clear.onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { area.frame = $0 }
    }
}
#endif

extension EnvironmentValues {
    @Entry var editorViewportFolder: URL? = nil
}

struct SoundDeskWorkspace: View {
    private enum Workspace {
        case timeline, instrument, mixer

        var title: String {
            switch self {
            case .timeline: "Timeline"
            case .instrument: "Instrument"
            case .mixer: "Mixer"
            }
        }
        var icon: String {
            switch self {
            case .timeline: "timeline.selection"
            case .instrument: "pianokeys.inverse.rectangle.stack"
            case .mixer: "slider.vertical.3"
            }
        }
    }

    private typealias LowerPane = WorkspaceLowerPane

    private enum Inspector: String {
        case clips = "Clip Options"
        case mixer = "Track Mixer"

        var icon: String { self == .clips ? "waveform.badge.gearshape" : "slider.vertical.3" }
    }

#if os(macOS)
    private static let hasClipOptionsSymbol = NSImage(systemSymbolName: Inspector.clips.icon,
                                                       accessibilityDescription: nil) != nil
    private static let hasInstrumentWorkspaceSymbol = NSImage(systemSymbolName: Workspace.instrument.icon,
                                                               accessibilityDescription: nil) != nil
#else
    private static let hasClipOptionsSymbol = UIImage(systemName: Inspector.clips.icon) != nil
    private static let hasInstrumentWorkspaceSymbol = UIImage(systemName: Workspace.instrument.icon) != nil
#endif

    private struct PendingTimingEdit {
        let change: SoundDeskPlayback.TimingChange
        let loop: ClosedRange<UInt64>
        let tempoPreview: SoundDeskPlayback.TempoPreview?
    }

    private struct TrackDrop {
        let boundary: Int
        let parent: UUID?
        let entersGroup: Bool
    }

    private struct TrackSnap: Equatable {
        let index: Int
        let parent: UUID?
    }

    private struct TrackMovePreview {
        let drop: TrackDrop
        let tracks: [SoundDeskProject.Track]
        let snap: TrackSnap
    }

    private struct TrackDragOrigin {
        let y: CGFloat
        let ancestorCount: Int
    }

    private struct TrackGutterTarget: Equatable, Hashable {
        let parent: UUID
        let row: Int
    }

    private struct PendingTrackMove {
        let operation: TrackEdit.Operation
        let tracks: [SoundDeskProject.Track]?
        let parent: UUID?
        let collapseSelection: SoundDeskProject.Row.ID?
    }

    private struct ClipMenuTarget {
        let clip: SoundDeskProject.Clip
        let track: SoundDeskProject.Row.ID
    }

    // Pointer changes must not invalidate every workspace view that checks for an active drag.
    @MainActor private final class ClipSelectionDrag {
        enum Mode {
            case marquee(TimelineMarqueeDrag)
            case timeRange
            case moveRange(ClipTimeRange, anchor: Int, newTrackIDs: [UUID])
        }

        let mode: Mode
        let origin: CGPoint
        let previous: Set<UUID>
        let primary: UUID?
        var pointer: CGPoint
        let touchSelection: Bool

        init(mode: Mode, origin: CGPoint, previous: Set<UUID>, primary: UUID?, pointer: CGPoint,
             touchSelection: Bool = false) {
            self.mode = mode
            self.origin = origin
            self.previous = previous
            self.primary = primary
            self.pointer = pointer
            self.touchSelection = touchSelection
        }
    }

    private struct ClipTimeRange: Equatable {
        let tracks: [UUID]
        let start: UInt64
        let end: UInt64
    }

    @MainActor @Observable fileprivate final class CatalogDrag {
        let newTrack = UUID()
        let kind: CatalogKind
        let entries: [String]
        var point: CGPoint

        init(kind: CatalogKind, entries: [String], point: CGPoint) {
            self.kind = kind
            self.entries = entries
            self.point = point
        }
    }

    private struct CatalogUnitTarget: Equatable {
        let row: SoundDeskProject.Row.ID?
        var insertion: EffectInsertPosition? = nil
        var owner: UUID? = nil
        var componentLane = false

        var track: UUID? { row?.subtrack ?? row?.track }
    }

    private struct PendingEffectInsertion {
        let request: CatalogUnitEdit
        let target: CatalogUnitTarget
    }

    @MainActor private final class InstalledEffectDrag {
        let source: CatalogUnitTarget
        let effects: [SoundDeskProject.Effect]
        var pointer: EffectStripDragRedirect.Pointer
        var redirecting = false
        var checkedRequest: CatalogUnitEdit?
        var compatible = false

        init(source: CatalogUnitTarget, effects: [SoundDeskProject.Effect], pointer: EffectStripDragRedirect.Pointer) {
            self.source = source
            self.effects = effects
            self.pointer = pointer
        }
    }

    private struct PendingEffectTransfer {
        let target: CatalogUnitTarget
        let effects: [SoundDeskProject.Effect]
        let originalIDs: Set<UUID>
        let copying: Bool
    }

    private struct ClipSnap: Equatable {
        let frame: Double?
        let track: UUID?
    }

    private struct LoopState: Equatable {
        let enabled: Bool
        let range: ClosedRange<UInt64>
    }

    let project: SoundDeskProject
    let playback: SoundDeskPlayback
    let accent: Color
    let theme: SoundDeskTheme
    @Binding var editorAuditionEnabled: Bool
    let documentUpdate: SoundDeskDocumentUpdate?
    let documentActivity: String?
    let documentExclusive: Bool
    let sourceOperationRunning: Bool
    let sourceWarnings: [String]
    let sourceActionsAvailable: (Bool) -> Void
    let inputDevice: AudioPreferences.Device?
    let midiConnected: Bool
    let recordingChanged: (Bool) -> Void
    let displaySnapshot: DisplaySnapshot
    let recoveredProject: (SoundDeskProject, String?) -> Void
    let separationAvailable: Bool
    let separateClip: (UUID) -> Void
    let loadBeatSample: (UUID, URL?, UUID?) -> Void
    let loadLayerSample: (UUID, UUID, URL?, UUID?, Bool) -> Void

    @Environment(\.soundDeskFrameLayout) private var frameLayout
    @Environment(\.soundDeskThemePalette) private var palette
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.appearsActive) private var appearsActive
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
#if os(iOS)
    @Environment(\.projectToolbarActions) private var projectActions
    // Match the macOS subheadline at the default iPad text size.
    @ScaledMetric(relativeTo: .subheadline) private var readoutFontSize: CGFloat = 11
#endif
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowScenario) private var workflowScenario
    @Environment(\.soundDeskWorkflowFixture) private var workflowFixture
    @State private var workflowTrackProbe: SoundDeskWorkflowScenario.TrackKeyboardStart?
    @State private var workflowRequestedEdit: SoundDeskWorkflowScenario.Editing?
    @State private var workflowHandledEdit: SoundDeskWorkflowScenario.Editing?

    private struct WorkflowEditRequest: Equatable {
        let edit: SoundDeskWorkflowScenario.Editing?
        let ready: Bool
    }
#endif

    @State private var modulationRevision: UInt64 = 0
    @State private var previewTracks: [SoundDeskProject.Track] = []
    @AppStorage("timeline.catalog.visible") private var catalogVisible = true
    @SceneStorage("timeline.catalog.kind") private var timelineCatalog = CatalogKind.effects
    @SceneStorage("instrument.catalog.kind") private var instrumentCatalog = CatalogKind.components
    @SceneStorage("mixer.catalog.kind") private var mixerCatalog = CatalogKind.effects
    @AppStorage("timeline.catalog.width") private var savedCatalogWidth = 282.0
    @AppStorage("timeline.editor.visible") private var legacyEditorVisible = false
    @AppStorage("timeline.lowerPane") private var savedLowerPane = ""
    @State private var savedEditorHeight = 0.0
    @AppStorage("timeline.mixer.returns") private var mixerReturnsVisible = true
    @AppStorage("timeline.mixer.master") private var mixerMasterVisible = true
    @AppStorage("timeline.mixer.faderHeight") private var mixerFaderHeight = MixerStripMetrics.defaultFaderHeight
    @State private var timelineReturnsVisible = true
    @State private var timelineMasterVisible = true
    @State private var returnBankHeight: CGFloat = 180
    @GestureState private var returnBankResize: CGFloat = 0
    @State private var returnScrollPosition = ScrollPosition(y: 0)
    @State private var returnScrollOffset: CGFloat = 0
    @State private var returnDrag: EffectStripDragPreview?
    @State private var returnDragOrder: [UUID] = []
    @State private var workspace = Workspace.timeline
    @State private var timelineInspector: Inspector?
    @State private var instrumentMixerVisible = false
    @State private var memoryDetailsVisible = false
    @State private var instrumentPage = InstrumentPage.all
    @State private var instrumentTrackEffectsTarget = false
    @State private var instrumentPanelFrame = CGRect.zero
    @State private var instrumentEffectsDropArea = EffectDropArea()
    @State private var instrumentEffectTabs = InstrumentEffectTabs()
    @State private var mixerMasterSelected = false
    @State private var mixerDropArea = MixerDropArea()
    @State private var mixerSourceScroll = ScrollPosition(idType: SoundDeskProject.Row.ID.self, x: 0)
    @State private var mixerReturnScroll = ScrollPosition(idType: SoundDeskProject.Row.ID.self, x: 0)
    @GestureState private var catalogResize: CGFloat?
    @State private var catalogResizeCancelled = false
    @State private var editorFitRequest: UUID?
    @State private var pianoViewport = PianoRoll.Viewport()
    @State private var audioViewport = AudioEditor.Viewport()
    @State private var beatViewport = BeatScrollViewport()
    @Environment(\.editorViewportFolder) private var editorViewportFolder
    @State private var editorViewportsReady = false
    @State private var editorViewportBaseline = ProjectEditorViewports()
    @State private var lowerEditorTrack: UUID?
    @State private var lowerEditorGestureActive = false
    @State private var lowerEditorClipPreview = false
    @State private var lowerEditorGestureCancellation = 0
    @State private var beatStrokeActive = false
    @State private var beatStrokeCancellation = 0
    @GestureState private var editorResize: CGFloat?
    @State private var editorResizeCancelled = false
    @State private var catalogLibrary = CatalogLibrary()
#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
    @State private var workflowCatalogFolder: String?
#endif
    @State private var pluginCatalogRevision: UInt64 = 0
    @State private var catalogAssets: [SoundDeskProject.Asset] = []
    @State private var catalogDrag: CatalogDrag?
    @State private var finderHover: FinderHover?
    @State private var finderPointer = FinderPointer()
    @State private var finderProbe: FinderProbe?
    @State private var finderExit: Task<Void, Never>?
    @State private var preparingFinderDrop: UUID?
    @State private var midiNoteClipboardFocused = false
    @State private var clipKeyboardScope: ClipKeyboardScope?
    @FocusState private var keyboardFocus: SoundDeskKeyboardFocus?
#if os(macOS)
    @State private var unitDeleteInput = UnitDeleteInput()
#endif
    @FocusState private var trackPanelFocus: SoundDeskProject.Row.ID?
    @State private var catalogCancelled = false
#if os(macOS)
    private var timelineFrame: CGRect { inputGeometry.pane }
#else
    @State private var timelineFrame: CGRect = .zero
#endif
    @State private var effectsDropArea = EffectDropArea()
    @State private var catalogUnitTarget: CatalogUnitTarget?
    @State private var catalogUnitSnap = TimelineSnapFeedback<CatalogUnitTarget>()
    @State private var pendingEffectInsertion: PendingEffectInsertion?
    @State private var installedEffectDrag: InstalledEffectDrag?
    @State private var installedEffectTarget: CatalogUnitTarget?
    @State private var liftedInstalledEffects: Set<UUID> = []
    @State private var installedEffectSnap = TimelineSnapFeedback<CatalogUnitTarget>()
    @State private var cancelledInstalledEffect: UUID?
    @State private var pendingEffectTransfer: PendingEffectTransfer?
    @State private var revealTransferredEffects: (target: CatalogUnitTarget, ids: [UUID])?
    @State private var catalogIncoming: Set<UUID> = []
    @State private var catalogComponentLayer: UUID?
    @State private var arrangementExpanded = false
    @State private var visibleArrangementLanes = Set(TimelineArrangementEdit.Lane.allCases)
    @State private var arrangementSelection: Set<TimelineArrangementEdit.Item> = []
    @State private var arrangementDragging = false
    @State private var arrangementCancellation = 0
    @State private var trackGain: [SoundDeskProject.Row.ID: Double] = [:]
    @State private var trackPan: [SoundDeskProject.Row.ID: Double] = [:]
    @State private var masterGain: Double?
    @State private var playbackReadings = SoundDeskPlaybackReadings()
    @GestureState private var rulerPointer: CGFloat?
    @State private var editorPlayheadDrag = EditorRuler.PlayheadDrag()
    @State private var rulerSnapFeedback = TimelineSnapFeedback<UInt64>()
    @State private var shiftHeld = false
    @State private var optionHeld = false
    @State private var commandHeld = false
    @GestureState private var draggingClip = false
    @State private var clipDrag: ClipDrag?
    @State private var samplerClipDrag: SamplerClipDrag?
    @State private var instrumentTabDropArea = InstrumentTabDropArea()
    @State private var samplerDropFrame = CGRect.null
    // Geometry used by input handlers can update without laying out the workspace again.
    @State private var inputGeometry = WorkspaceInputGeometry()
    private var clipDropRootFrame: CGRect { inputGeometry.clipDropRoot }
    @State private var beatEditorDropGeometry = BeatEditorDropGeometry()
    @State private var beatEditorHeaderFocused = false
    @State private var beatEditorReordering = false
    @State private var beatSampleTarget: UUID?
    @State private var selectionDrag: ClipSelectionDrag?
    @State private var timeRange: ClipTimeRange?
    @State private var liveTimeRange: ClipTimeRange?
    @State private var rangeSnapFeedback = TimelineSnapFeedback<UInt64>()
    @State private var clipTimeSnapFeedback = TimelineSnapFeedback<Double>()
    @State private var clipLaneSnapFeedback = TimelineSnapFeedback<UUID>()
    @State private var finderSnapFeedback = TimelineSnapFeedback<Double>()
    @State private var cancelledClipDrag = false
    @State private var clipPreview: [SoundDeskProject.Track]?
    @State private var previewPatterns: [UUID: ClipPattern] = [:]
    @State private var editedPatterns: [UUID: ClipPattern] = [:]
    @State private var sourceRevision: UInt64 = 0
    @State private var sourceWaveforms: [UUID: SoundDeskProject.Waveform] = [:] {
        didSet { sourceRevision &+= 1 }
    }

    private var analysisSource: ClipAnalysisSource {
        .init(session: ObjectIdentifier(playback), project: currentProject.projectId,
              revision: sourceRevision, sampleRate: currentProject.sampleRateHz)
    }
    @State private var hoveredClip: UUID?
    @State private var clipRequest: TimelineClipPlacement?
    @State private var pendingClipPlacement: TimelineClipPlacement.Pending?
    private var pendingClipEdit: TimelineClipPlacement? { pendingClipPlacement?.request }
#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
    @State private var holdClipPlacementReply = false
#endif
    private var canConsumeClipPlacementReply: Bool {
#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
        !holdClipPlacementReply
#else
        true
#endif
    }
    @State private var timingProject: SoundDeskProject?
    @State private var pendingTimingEdit: PendingTimingEdit?
    private var canConsumeTimingReply: Bool {
#if WORKFLOW_EVIDENCE
        !displaySnapshot.workflowHoldTempoReply
#else
        true
#endif
    }
    @State private var reflectedLoop: LoopState?
    @State private var queuedTiming: SoundDeskPlayback.TimingChange?
    @State private var effectKnobSession = EffectKnobSession()
    @State private var signaturePreview: (frame: UInt64, value: SoundDeskProject.Signature)?
    @State private var signatureCancellation = 0
    @State private var engineTrackIDs: Set<UUID> = []
    @State private var audioReady = false
    @State private var canUndo = false
    @State private var canRedo = false
    @State private var projectModified = false
    @State private var historyPending = false
    @State private var tempoHistoryOpen = false
    @State private var tempoDragging = false
    @State private var audioUnavailable = false
    @State private var playing = false
    @State private var buffering = false
    @State private var canStop = false
    @State private var playbackError: String?
    @State private var selectedTracks: Set<SoundDeskProject.Row.ID> = []
    @State private var clipHighlights = TimelineClipHighlights()
    @State private var restingSelection = TimelineClipMarquee.Selection(ids: [], primary: nil)
    @State private var normalizationRequest: TimelineClipCommandRequest?
    @GestureState private var draggingTrack = false
    @State private var cancelledTrackDrag = false
    @State private var trackDragSelection: Set<UUID>?
    @State private var trackDragOrigins: [SoundDeskProject.Row.ID: TrackDragOrigin] = [:]
    @State private var trackDragAnchor: (pointer: CGFloat, center: CGFloat) = (0, 0)
    @State private var trackDragPointer: CGPoint?
    @State private var trackMovePreview: TrackMovePreview?
    @State private var trackSnapFeedback = TimelineSnapFeedback<TrackSnap>()
    @State private var pendingTrackMove: PendingTrackMove?
    @State private var trackRename: TrackNameEdit?
    @State private var mutedTracks: Set<SoundDeskProject.Row.ID> = []
    @State private var soloedTracks: Set<SoundDeskProject.Row.ID> = []
    @State private var armedTracks: Set<SoundDeskProject.Row.ID> = []
    @State private var inputMonitors: Set<UUID> = []
    @State private var monitorPermissionPending = false
    @State private var inputRoutes: [UUID: (device: AudioPreferences.Device?, channels: AudioRecording.Channels)] = [:]
    @State private var recordingInputChannels = 1
    @State private var recording = false
    @State private var recordingReady = false
    @State private var recordingFinalizing = false
    @State private var recordRequested = false
    @State private var requestingMicrophone = false
    @State private var frozenAudioTracks: Set<UUID> = []
    @State private var recordingTrack: SoundDeskProject.Row.ID?
    @State private var recordingExtent: UInt64 = 0

    @State private var collapsedTracks: Set<UUID> = []
    @State private var loopEnabled = false
    @State private var metronomeEnabled = false
    @AppStorage("countInEnabled") private var countInEnabled = SoundDeskDefaults.shared.countInEnabled
    @AppStorage("countInBars") private var countInBars = SoundDeskDefaults.shared.countInBars
    @AppStorage("midiNoteSplit") private var midiNoteSplit = SoundDeskDefaults.shared.midiNoteSplit
    @State private var loopRange: ClosedRange<UInt64> = 0...1
    @State private var zoom = SoundDeskDefaults.shared.timelineDisplay.horizontalZoom
    @State private var fittingArrangement = false
    @State private var trackSize = SoundDeskDefaults.shared.timelineDisplay.trackHeight.value
    @State private var viewportWidth: CGFloat = 1
    private var workspaceHeight: CGFloat { inputGeometry.height }
    @State private var verticalOffset: CGFloat = 0
    private var verticalScrollLimit: CGFloat { inputGeometry.verticalScrollLimit }
    @State private var verticalScrollPosition = ScrollPosition(y: 0)
    @State private var horizontalOffset: CGFloat = 0
    @State private var pendingZoomOffset: CGFloat?
    @State private var scrollPosition = ScrollPosition(x: 0)
    @State private var panningTimeline = false
    @State private var timelineTouchPanOrigin: CGPoint?

    private static let timelineCoordinates = "Timeline"
    private let minimumCatalogWidth: CGFloat = 240
    private var clipTitleHeight: CGFloat { rowHeight == WorkspaceZoom.minimumTrackRowHeight ? rowHeight : 20 }
    private let clipCornerRadius: CGFloat = 5
    private let headerWidth: CGFloat = 216
    private let gutter: CGFloat = 16
    private let rulerHeight = TimelineRulerMetrics.height
    private let loopBandHeight = TimelineRulerMetrics.loopBandHeight
    private var masterHeight: CGFloat { workspace == .timeline && !timelineMasterVisible ? 0 : 42 }

    private func timelineRows(in tracks: [SoundDeskProject.Track], collapsed: Set<UUID>) -> [SoundDeskProject.Row] {
        let rows = project.visibleRows(collapsed: collapsed, in: tracks)
        guard workspace == .timeline else { return rows }
        let returns = Set(tracks.filter { $0.kind == "return" }.map(\.id))
        return rows.filter { !returns.contains($0.id.track) }
    }

    private func timelineReturnRows(in tracks: [SoundDeskProject.Track]) -> [SoundDeskProject.Row] {
        guard workspace == .timeline, timelineReturnsVisible else { return [] }
        let returns = Set(tracks.filter { $0.kind == "return" }.map(\.id))
        return project.visibleRows(collapsed: [], in: tracks).filter { returns.contains($0.id.track) }
    }

    private func returnBankLayout(height: CGFloat, count: Int) -> ReturnBankLayout {
        .init(rowCount: count, rowHeight: rowHeight, workspaceHeight: height, headerHeight: laneTop,
              masterHeight: masterHeight == 0 ? 0 : masterHeight + 1,
              preferredHeight: max(48, returnBankHeight - returnBankResize))
    }

    private var timelineReturnCount: Int {
        guard workspace == .timeline, timelineReturnsVisible else { return 0 }
        return previewTracks.lazy.filter { $0.kind == "return" }.count
    }

    private var scrollingTrackBottom: CGFloat {
        if workspace == .timeline {
            return returnBankLayout(height: workspaceHeight, count: timelineReturnCount).top
        }
        return workspaceHeight - masterHeight - 1
    }

    private func returnRow(at point: CGPoint) -> SoundDeskProject.Row? {
        guard (0..<(headerWidth + gutter + viewportWidth)).contains(point.x) else { return nil }
        let layout = returnBankLayout(height: workspaceHeight, count: timelineReturnCount)
        guard let index = layout.row(at: point.y, scrollOffset: returnScrollOffset) else { return nil }
        let rows = timelineReturnRows(in: previewTracks)
        return rows.indices.contains(index) ? rows[index] : nil
    }
    private let meterInset: CGFloat = 7
    private let meterSpacing: CGFloat = 7
    private var selectedTrackHeaderFill: Color { accent.opacity(0.14) }
    private var selectedTrackLaneFill: Color { accent.opacity(0.09) }
    private var trackBackground: Color { palette?.panel ?? Color.controlBackground }
    private var laneBackground: Color { palette?.background ?? Color.soundDeskTextBackground }
    private static let timingGold = Color(red: 175.0 / 255, green: 140.0 / 255, blue: 62.0 / 255)

    private var levelRailColor: Color { palette?.color("input") ?? theme.levelRail(in: colorScheme) }
    private var loopState: LoopState { LoopState(enabled: loopEnabled, range: loopRange) }
    private var currentProject: SoundDeskProject { timingProject ?? project }
    private var displayClock: ProjectClock {
        guard let signaturePreview else { return currentProject.clock }
        return ProjectClock(rate: currentProject.sampleRateHz, bpm: currentProject.tempoBpm ?? 120,
                             signature: currentProject.timeSignature ?? .commonTime, timing: currentProject.timing,
                             signaturePreview: signaturePreview)
    }
    private var trackBorder: Color { palette?.border ?? Color(white: colorScheme == .dark ? 0.22 : 0.78) }
    private var laneDivider: Color { palette?.color("divider") ?? trackBorder }
    private var timelinePlayhead: UInt64 {
        guard let rulerPointer else { return playbackReadings.frame }
        return seekPlacement(at: rulerPointer, scale: timelineScale).frame
    }
    private var playhead: UInt64 { editorPlayheadDrag.preview ?? timelinePlayhead }
    private var rowHeight: CGFloat { WorkspaceZoom.trackRowHeight(at: trackSize) }
    private var contentSeconds: Double {
        let lastClip = previewTracks.lazy.flatMap(\.clips).map(\.endFrame).max() ?? 0
        let end = currentProject.seconds(max(currentProject.lastFrame, lastClip, project.transport.playheadFrame,
                                      loopRange.upperBound, recordingExtent))
        let lastMarker = (currentProject.markers ?? []).map(currentProject.clock.markerEnd).max() ?? 0
        let lastTempo = Double(currentProject.timing?.tempos?.last?.startFrame ?? 0)
        let lastSignature = Double(currentProject.timing?.signatures?.last?.startFrame ?? 0)
        return max(max(end, max(lastMarker, lastTempo, lastSignature) / Double(currentProject.sampleRateHz)) + 2, 12)
    }

    private var scrollExtent: Double { max(60, contentSeconds) + 30 }
    private var timelineScale: Double { fittingArrangement ? viewportWidth / contentSeconds : zoom }
    private var lastSeekFrame: UInt64 { frame(at: scrollExtent) }

    private func frame(at seconds: Double) -> UInt64 {
        let frames = (seconds * Double(currentProject.sampleRateHz)).rounded(.down)
        return frames >= Double(UInt64.max) ? UInt64.max : UInt64(frames)
    }

    private var timelineBody: some View {
        GeometryReader { geometry in
            let viewport = max(1, geometry.size.width - headerWidth - gutter)
            let fitZoom = viewport / contentSeconds
            let scale = fittingArrangement ? fitZoom : zoom
            let width = max(viewport, scrollExtent * scale)
            let shownTracks = trackMovePreview?.tracks ?? pendingTrackMove?.tracks ?? previewTracks
            let dropParent = trackMovePreview?.drop.parent ?? pendingTrackMove?.parent
            let shownCollapsed = dropParent.map { collapsedTracks.subtracting([$0]) } ?? collapsedTracks
            let rows = timelineRows(in: shownTracks, collapsed: shownCollapsed)
            let destinationGutter = timelineGutterTarget(in: rows)
            let returns = timelineReturnRows(in: shownTracks)
            let bank = returnBankLayout(height: geometry.size.height, count: returns.count)
            let marqueeLayout = TimelineMarqueeDrag.Layout(
                rows: rows, scale: scale, sampleRate: currentProject.sampleRateHz, rowHeight: rowHeight,
                viewport: CGSize(width: viewport, height: max(0, bank.top - laneTop)))
            let existing = Set(previewTracks.map(\.id))
            let added = (arrangementClipPreview ?? []).filter { !existing.contains($0.id) }
            let ghosts = project.visibleRows(collapsed: [], in: added)
            let layoutRowCount = rows.count + (finderHover == nil ? ghosts.count : 0)
            // A preview can occupy the empty drop row without extending the scroll range again.
            let scrollRowCount = max(layoutRowCount, rows.count + 1)
            let height = bodyHeight(geometry.size.height - bank.height, rowCount: scrollRowCount)
            let grid = TimelineGrid(clock: displayClock, scale: scale, offset: horizontalOffset, viewport: viewport,
                                    palette: palette)

            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 0) {
                    trackToolbar
                        .frame(height: rulerHeight)
                        .overlay(alignment: .trailing) { Rectangle().fill(trackBorder).frame(width: 1) }
                    Color.clear.frame(width: gutter)
                    VStack(spacing: 0) {
                        TimelineLoopBand(
                            range: $loopRange, enabled: loopControl, shiftHeld: $shiftHeld, activeTint: Self.timingGold,
                            framesPerPoint: Double(currentProject.sampleRateHz) / scale,
                            offset: horizontalOffset, limit: lastSeekFrame, grid: grid, clock: currentProject.clock,
                            seek: { seekFromRuler(at: $0, scale: scale) }
                        )
                        .allowsHitTesting(!historyPending && !recordingBusy)
                        .frame(height: loopBandHeight)
                        .overlay(alignment: .bottom) {
                            Rectangle().fill(laneDivider).frame(height: 1)
                                .allowsHitTesting(false)
                                .accessibilityHidden(true)
                        }
                        SoundDeskLiveView { ruler(scale: scale, viewport: viewport) }
                    }
                    .frame(width: viewport)
                    .background { grid.lines(.ruler(loopBandHeight: loopBandHeight)) }
                }
                .frame(height: rulerHeight)
                .frame(width: geometry.size.width, alignment: .leading)
                .background(trackBackground)
                Rectangle().fill(trackBorder).frame(height: 1)
                if arrangementExpanded, !visibleArrangementLanes.isEmpty {
                    TimelineArrangement(
                        project: currentProject, pendingTempo: pendingTimingEdit?.tempoPreview,
                        lanes: TimelineArrangementEdit.Lane.allCases.filter(visibleArrangementLanes.contains),
                        visibility: arrangementVisibility, grid: grid, headerWidth: headerWidth, gutter: gutter,
                        trackBackground: trackBackground, laneBackground: laneBackground, trackBorder: trackBorder,
                        accent: accent, playhead: { playhead }, frameLimit: lastSeekFrame, editable: canEditTracks && !playing,
                        addButtonsAvailable: appearsActive && !playing && timelineEditingAvailable(ignoringRulerDrag: true),
                        shiftHeld: shiftHeld, optionHeld: optionHeld, cancellation: arrangementCancellation, selection: $arrangementSelection,
                        dragging: $arrangementDragging, apply: { requestTimingEdit(.arrangement($0)) }, seek: { seek(to: $0) }
                    )
                }

                ScrollView(.vertical) {
                    HStack(alignment: .top, spacing: 0) {
                        LazyVStack(alignment: .leading, spacing: 0) {
                            ForEach(Array(rows.enumerated()), id: \.element.id) { index, track in
                                let nextDepth = index + 1 < rows.count ? rows[index + 1].depth : 0
                                timelineTrackHeader(track, separatorDepth: nextDepth,
                                                    isCollapsed: shownCollapsed.contains(track.id.track),
                                                    destination: destinationGutter)
                                    .modifier(trackRowPosition(track, index: index, inStack: true))
                            }
                            ForEach(ghosts) { track in
                                trackHeader(track, separatorDepth: 0, isCollapsed: false)
                                    .opacity(0.65)
                                    .allowsHitTesting(false)
                            }
                        }
                        .animation(trackStackAnimation, value: rows.map(\.id))
                        .background(alignment: .topLeading) {
                            timelineDragGutters(in: rows, target: destinationGutter)
                        }
                        .frame(width: headerWidth)
                        .frame(minHeight: height, alignment: .top)
                        .background(alignment: .bottom) {
                            Color.clear
                                .frame(height: max(0, height - CGFloat(layoutRowCount) * rowHeight))
                                .contentShape(Rectangle())
                                .onTapGesture(perform: clearSelection)
                                .contextMenu {
                                    if canEditTracks { trackCreationContextMenu(parent: nil) }
                                }
                        }

                        ZStack(alignment: .topLeading) {
                            ForEach(Array(rows.enumerated()), id: \.element.id) { index, track in
                                laneSurface(track, index: index)
                                    .background(trackDragOrigins[track.id] == nil ? Color.clear : laneBackground)
                                    .modifier(trackRowPosition(track, index: index))
                            }
                            ForEach(Array(ghosts.enumerated()), id: \.element.id) { index, track in
                                laneSurface(track, index: rows.count)
                                    .offset(y: CGFloat(rows.count + index) * rowHeight)
                            }
                        }
                        .frame(width: gutter)
                        .frame(height: height, alignment: .top)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)

                        ScrollView(.horizontal) {
                            ZStack(alignment: .topLeading) {
                                LazyVStack(alignment: .leading, spacing: 0) {
                                    ForEach(Array(rows.enumerated()), id: \.element.id) { index, track in
                                        lane(track, index: index, width: width, grid: grid, layout: marqueeLayout)
                                            .modifier(trackRowPosition(track, index: index, inStack: true))
                                    }
                                    ForEach(ghosts) { track in
                                        lane(track, index: rows.count, width: width, grid: grid, layout: marqueeLayout, isNew: true)
                                            .allowsHitTesting(false)
                                    }
                                }
                                .animation(trackStackAnimation, value: rows.map(\.id))
                                let occupiedHeight = CGFloat(layoutRowCount) * rowHeight
                                if height > occupiedHeight {
                                    Color.clear
                                        .frame(width: width, height: height - occupiedHeight)
                                        .contentShape(Rectangle())
                                        .onTapGesture(perform: clearSelection)
                                        .gesture(clipGesture(track: nil, layout: marqueeLayout))
                                        .offset(y: occupiedHeight)
                                        .accessibilityHidden(true)
                                }
                            }
                            .frame(width: width, height: height, alignment: .topLeading)
                            .background { OverlayScrollers().accessibilityHidden(true) }
                            .overlay(alignment: .topLeading) {
                                if case .marquee(let drag) = selectionDrag?.mode {
                                    MarqueeOverlay(drag: drag) { rect in
                                        selectionArtwork(rect, opacity: 0.15)
#if WORKFLOW_EVIDENCE
                                            .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) {
                                                displaySnapshot.workflowMarqueeWidth = $0
                                            }
                                            .onDisappear { displaySnapshot.workflowMarqueeWidth = nil }
#endif
                                    }
                                }
                            }
                        }
                        .frame(width: viewport)
                        .scrollPosition($scrollPosition)
                        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.x } action: { _, value in
                            horizontalOffset = max(0, value)
                            updateSelectionDrag()
                            refreshFinderPreview()
                        }
                        .onScrollPhaseChange { _, phase in
                            panningTimeline = phase == .tracking || phase == .interacting || phase == .decelerating
                            if panningTimeline { playbackReadings.timelineFollow.suspend() }
                        }
                    }
                    .overlay(alignment: .topLeading) {
                        if let row = installedEffectTarget?.row, installedEffectTarget?.owner == nil,
                           installedEffectTarget?.insertion == nil, let index = rows.firstIndex(where: { $0.id == row }) {
                            Rectangle().strokeBorder(accent, lineWidth: 1)
                                .frame(width: geometry.size.width, height: rowHeight)
                                .offset(y: CGFloat(index) * rowHeight)
                                .allowsHitTesting(false)
                                .accessibilityHidden(true)
                        }
                    }
                    .background { OverlayScrollers().accessibilityHidden(true) }
                }
                .frame(width: geometry.size.width, alignment: .leading)
                .background(alignment: .topLeading) {
                    HStack(spacing: 0) {
                        trackBackground.frame(width: headerWidth)
                        Color.clear.frame(width: gutter)
                        grid.lines(.lanes).frame(width: viewport)
                    }
                    .background(laneBackground)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                }
                .overlay(alignment: .topLeading) {
                    Rectangle().fill(trackBorder)
                        .frame(width: 1)
                        .offset(x: headerWidth - 1)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
                .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, value in
                    verticalOffset = max(0, value)
                    updateSelectionDrag()
                    if let drag = clipDrag, case .move = drag.mode {
                        beatSampleTarget = beatSampleDrop(at: drag.location)
                        updateClipPreview(free: shiftHeld, copy: optionHeld)
                    }
                    if let trackDragPointer { updateTrackMovePreview(at: trackDragPointer) }
                    if let catalogDrag { updateCatalogPreview(catalogDrag) }
                    refreshFinderPreview()
                    refreshInstalledEffectDrop()
                }
                .onScrollGeometryChange(for: CGFloat.self) {
                    max(0, $0.contentSize.height - $0.containerSize.height)
                } action: { _, value in
                    inputGeometry.verticalScrollLimit = value
                }
                .scrollPosition($verticalScrollPosition)

                if bank.height > 0 {
                    timelineReturnBank(returns, grid: grid, layout: bank)
                }
                if timelineMasterVisible {
                    Rectangle().fill(trackBorder).frame(height: 1)
                    masterRow
                }
            }
            .frame(width: geometry.size.width, alignment: .leading)
#if WORKFLOW_EVIDENCE
            .background {
                if workflowScenario?.timelineSelection == true || workflowScenario?.checkEditorFit == true {
                    let points = workflowTimelineSelectionPoints(size: geometry.size, rows: rows,
                                                                 scale: scale, bank: bank)
                    Color.clear
                        .onGeometryChange(for: [String: CGPoint].self, of: { geometry in
                            let origin = geometry.frame(in: .global).origin
                            return points.mapValues { CGPoint(x: origin.x + $0.x, y: origin.y + $0.y) }
                        }) { points in
                            displaySnapshot.workflowTimelineSelectionPoints = points
                        }
                        .allowsHitTesting(false)
                }
            }
#endif
            .coordinateSpace(.named(Self.timelineCoordinates))
            .focusable()
            .focusEffectDisabled()
            .focused($keyboardFocus, equals: .timeline)
#if os(iOS)
            .onUnitArrowPress { forward in
                guard case .trackHeader(let id) = clipKeyboardScope else { return .ignored }
                return navigateTracks(from: id, forward: forward)
            }
#endif
            .onDrop(of: [.fileURL], delegate: FinderDrop(hover: hoverFinderFile,
                prepare: prepareFinderDrop, exit: scheduleFinderExit))
            .onDisappear {
                cancelSelectionDrag()
                endFinderDrop()
            }
            .pointerStyle(trackDragSelection != nil
                          ? pointerStyle(for: trackMovePreview == nil ? .operationNotAllowed : .closedHand)
                          : selectionPointerStyle ?? (clipDrag == nil ? nil : clipDragPointerStyle))
            .overlay(alignment: .topLeading) {
                SoundDeskLiveView { playheadMarker(grid: grid) }
                    .padding(.leading, headerWidth + gutter)
                    .padding(.top, loopBandHeight)
                    .padding(.bottom, masterHeight)
            }
            .background {
#if os(iOS)
                timelineTouchNavigation(width: width, viewport: viewport, bottom: bank.top, layout: marqueeLayout)
#else
                WorkspaceZoomInput(pinnedScrollRegion: CGRect(x: headerWidth + gutter, y: rulerHeight + 1,
                                                               width: viewport, height: arrangementHeight),
                                   pointerModifiers: { modifiers in
                    updateModifiers(shift: modifiers.contains(.shift), option: modifiers.contains(.option),
                                    command: modifiers.contains(.command))
                }, primaryClick: focusTimelineClipboard, secondaryClick: selectTrackForContextMenu,
                   cancelGesture: effectKnobSession.cancel, escape: handleEscape) { action, point in
                    let x = point.x - headerWidth - gutter
                    guard (0..<geometry.size.width).contains(point.x),
                          (0..<max(0, geometry.size.height - masterHeight)).contains(point.y) else { return false }
                    switch action {
                    case .panTime(let delta):
                        playbackReadings.timelineFollow.suspend()
                        let next = min(width - viewport, max(0, horizontalOffset + delta))
                        scrollPosition.scrollTo(x: next)
                    case .panTracks(let delta):
                        playbackReadings.timelineFollow.suspend()
                        if bank.height > 0, point.y >= bank.top {
                            let limit = max(0, CGFloat(returns.count) * rowHeight - bank.height)
                            returnScrollPosition.scrollTo(y: min(limit, max(0, returnScrollOffset + delta)))
                        } else {
                            verticalScrollPosition.scrollTo(y: min(verticalScrollLimit, max(0, verticalOffset + delta)))
                        }
                    case .time(let factor):
                        guard (0..<viewport).contains(x) else { return false }
                        let current = fittingArrangement ? scale : zoom
                        setHorizontalZoom(current * factor, anchor: x, scale: current, viewport: viewport)
                    case .tracks(let factor):
                        trackSize = WorkspaceZoom.zoomTrackHeight(trackSize, by: factor)
                    }
                    return true
                }
#endif
            }
            .onChange(of: marqueeLayout.viewport) { _, _ in refreshMarquee(marqueeLayout) }
            .onChange(of: rowHeight) { _, _ in refreshMarquee(marqueeLayout) }
            .onChange(of: marqueeLayout.sampleRate) { _, _ in refreshMarquee(marqueeLayout) }
            .onChange(of: collapsedTracks) { _, _ in refreshMarquee(marqueeLayout) }
            .onChange(of: scale) { _, _ in
                refreshMarquee(marqueeLayout)
                if let offset = pendingZoomOffset {
                    scrollPosition.scrollTo(x: offset)
                    pendingZoomOffset = nil
                }
            }
            .onChange(of: viewport, initial: true) { _, width in viewportWidth = width }
            .onChange(of: geometry.size.height, initial: true) { _, height in inputGeometry.height = height }
        }
    }

#if os(iOS)
    private func timelineTouchNavigation(width: CGFloat, viewport: CGFloat, bottom: CGFloat,
                                         layout: TimelineMarqueeDrag.Layout) -> TouchViewportNavigation {
        let leading = headerWidth + gutter
        let input = TouchViewportNavigation(scope: .timeline, top: laneTop, bottom: bottom, leading: leading,
            enabled: { appearsActive && canEditTimeline && !arrangementDragging && catalogDrag == nil },
            clipDragAt: timelineClipDragFromTouch,
            pan: { panTimelineFromTouch(by: $0, phase: $1, horizontalLimit: width - viewport) },
            zoom: { factor, point in
                let scale = timelineScale
                setHorizontalZoom(scale * factor, anchor: point.x - leading, scale: scale, viewport: viewport)
            }, select: { selectClipsFromTouch(at: $0, phase: $1, layout: layout) })
#if targetEnvironment(simulator)
        var fixture = input
        fixture.workflowViewport = {
            (CGPoint(x: horizontalOffset, y: verticalOffset), timelineScale, selectedClips.count)
        }
        return fixture
#else
        return input
#endif
    }

    private func timelineClipDragFromTouch(at point: CGPoint) -> TouchViewportNavigation.ClipDrag? {
        let origin = lanePoint(point)
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        let index = Int(floor(origin.y / rowHeight))
        guard rows.indices.contains(index), rows[index].id.subtrack == nil else { return nil }
        let track = rows[index]
        guard let (clip, mode) = clipHit(in: track, x: origin.x, y: origin.y - CGFloat(index) * rowHeight,
                                       moveFromBody: true) else { return nil }
        return { location, phase in
            switch phase {
            case .began:
                guard canEditTimeline, !arrangementDragging, catalogDrag == nil else { return }
                playbackReadings.timelineFollow.suspend()
                beginClipDrag(track: track, clip: clip, mode: mode, origin: point)
                updateClipDrag(at: location)
            case .changed:
                if clipDrag != nil { updateClipDrag(at: location) }
            case .ended:
                finishClipDrag(at: location)
                cancelledClipDrag = false
            case .cancelled:
                cancelClipDrag()
                cancelledClipDrag = false
            }
        }
    }

    private func panTimelineFromTouch(by translation: CGPoint, phase: WorkspaceZoom.TouchPhase, horizontalLimit: CGFloat) {
        defer {
            if phase == .ended || phase == .cancelled { timelineTouchPanOrigin = nil }
        }
        if phase == .began {
            playbackReadings.timelineFollow.suspend()
            timelineTouchPanOrigin = CGPoint(x: horizontalOffset, y: verticalOffset)
        }
        guard phase != .cancelled, let origin = timelineTouchPanOrigin else { return }
        let next = WorkspaceZoom.panOrigin(origin, by: translation,
                                          limit: CGPoint(x: horizontalLimit, y: verticalScrollLimit))
        scrollPosition.scrollTo(x: next.x)
        verticalScrollPosition.scrollTo(y: next.y)
    }

    private func selectClipsFromTouch(at point: CGPoint, phase: WorkspaceZoom.TouchPhase,
                                      layout: TimelineMarqueeDrag.Layout) {
        switch phase {
        case .began:
            guard canEditTimeline else { return }
            playbackReadings.timelineFollow.suspend()
            clipKeyboardScope = .timeline
            keyboardFocus = .timeline
            selectionDrag = startMarquee(at: point, layout: layout, toggle: shiftHeld, touch: true)
        case .changed, .ended:
            guard let drag = selectionDrag, drag.touchSelection, case .marquee(let marquee) = drag.mode else { return }
            let current = lanePoint(point)
            if marquee.rectangle != nil || hypot(current.x - drag.origin.x, current.y - drag.origin.y) >= 4 {
                drag.pointer = point
                updateSelectionDrag()
                if phase == .ended { finishSelectionDrag() }
            } else if phase == .ended {
                resetSelectionDrag()
            }
        case .cancelled:
            if selectionDrag?.touchSelection == true { cancelSelectionDrag() }
        }
    }
#endif

    private func timelineReturnBank(_ rows: [SoundDeskProject.Row], grid: TimelineGrid,
                                    layout bank: ReturnBankLayout) -> some View {
        let ids = rows.map(\.id.track)
        let layout = EffectStripDragLayout(widths: Array(repeating: rowHeight, count: ids.count), gap: 0)
        let drag = returnDragOrder == ids ? returnDrag : nil
        let targeted = installedEffectTarget ?? catalogUnitTarget
        return ScrollView(.vertical) {
            VStack(spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                    HStack(spacing: 0) {
                        trackHeader(row, separatorDepth: 0, isCollapsed: false, inReturnBank: true)
                            .overlay(alignment: .trailing) {
                                Rectangle().fill(trackBorder).frame(width: 1).allowsHitTesting(false)
                            }
                        laneSurface(row, index: index).frame(width: gutter).allowsHitTesting(false)
                        laneSurface(row, index: index)
                            .background { grid.lines(.lanes).allowsHitTesting(false) }
                            .contentShape(Rectangle())
                            .onTapGesture { selectTrackFromTimelineLane(row.id) }
                    }
                    .background(laneBackground)
                    .overlay {
                        if targeted?.row == row.id, targeted?.insertion == nil {
                            Rectangle().strokeBorder(accent, lineWidth: 1).allowsHitTesting(false)
                        }
                    }
                    .groupStripOffset(drag, index: index, axis: .vertical, animate: !reduceMotion)
                }
            }
            .effectStripMonitor(enabled: canEditTracks, strips: ids, layout: layout, axis: .vertical,
                handle: CGRect(x: 4, y: 0, width: rowHeight - 4, height: headerWidth),
                scopeAtPress: { index, _ in
                    .init(pressed: index, ids: ids, selection: Set(selectedTracks.map(\.track)), layout: layout)
                }, catalogDragActive: catalogDrag?.kind == .effects || installedEffectDrag != nil,
                click: canEditTracks ? { id, _, count in
                    guard let row = rows.first(where: { $0.id.track == id }) else { return }
                    if count == 2 { beginRename(row) } else { selectTrackFromPanel(row.id) }
                } : nil) { next in
                    if let next, let scope = next.scope, returnDrag?.held != true {
                        returnDragOrder = ids
                        let selection = Set(scope.movingRows.map { rows[$0].id })
                        if selectedTracks != selection { setTrackSelection(selection) }
                    }
                    returnDrag = next
                } commit: { _, _, drop in
                    guard let scope = drop.scope, let target = drop.target else { return }
                    var order = scope.remainingRows.map { ids[$0] }
                    order.insert(contentsOf: scope.movingRows.map { ids[$0] }, at: target)
                    requestTrackEdit(.init(operation: .reorderReturns, selection: order))
                    if pendingTrackMove == nil { returnDrag = nil }
                }
        }
        .frame(height: bank.height)
        .background { OverlayScrollers().accessibilityHidden(true) }
        .scrollPosition($returnScrollPosition)
        .onScrollGeometryChange(for: CGFloat.self, of: { $0.contentOffset.y }) { _, y in
            returnScrollOffset = max(0, y)
            if let catalogDrag { updateCatalogPreview(catalogDrag) }
            refreshInstalledEffectDrop()
        }
        .onChange(of: ids) { _, _ in returnDrag = nil }
        .onChange(of: pendingTrackMove == nil) { _, idle in if idle { returnDrag = nil } }
        .onDisappear {
            returnDrag = nil
            returnScrollOffset = 0
            returnScrollPosition = ScrollPosition(y: 0)
        }
        .overlay(alignment: .top) { returnBankDivider }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Timeline Return Tracks")
    }

    private var returnBankDivider: some View {
        Color.clear.frame(height: 4)
            .overlay(alignment: .top) { Rectangle().fill(trackBorder).frame(height: 1) }
            .contentShape(Rectangle())
            .pointerStyle(pointerStyle(for: .resizeUpDown))
            .gesture(DragGesture(minimumDistance: 1, coordinateSpace: .named(Self.timelineCoordinates))
                .updating($returnBankResize) { drag, delta, _ in delta = drag.translation.height }
                .onEnded { returnBankHeight = max(48, returnBankHeight - $0.translation.height) },
                isEnabled: canTogglePanels)
            .accessibilityLabel("Return Track Bank Height")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: returnBankHeight += rowHeight
                case .decrement: returnBankHeight = max(48, returnBankHeight - rowHeight)
                @unknown default: break
                }
            }
    }

    private func mixerHeaderTint(_ rgb: SoundDeskProject.RGB?) -> Color {
        trackBackground.mix(with: color(rgb), by: colorScheme == .dark ? 0.45 : 0.32)
    }

    private var mixerBody: some View {
        let tracks = Dictionary(previewTracks.map { ($0.id, $0) }, uniquingKeysWith: { _, latest in latest })
        let returns = previewTracks.filter { $0.kind == "return" }
        let rows = project.visibleRows(collapsed: collapsedTracks, in: previewTracks)
        let visible = rows.filter { mixerReturnsVisible || tracks[$0.id.track]?.kind != "return" }
        let sendSlots = visible.lazy.filter { $0.id.subtrack == nil }.map { tracks[$0.id.track]?.sends?.count ?? 0 }.max() ?? 0
        let effectSlots = max(visible.map { mixerEffects($0.id, tracks: tracks).count }.max() ?? 0,
                              mixerMasterVisible ? currentProject.master.effects?.count ?? 0 : 0)
        return MixerView(tracks: previewTracks, rows: rows,
                      selection: selectedTracks,
                      background: laneBackground, border: trackBorder, headerTint: mixerHeaderTint,
                      returnsVisible: mixerReturnsVisible, masterVisible: mixerMasterVisible,
                      dropArea: mixerDropArea, editable: canEditTracks, editPending: pendingTrackMove != nil,
                      catalogDragging: catalogDrag?.kind == .effects || installedEffectDrag != nil,
                      updateDrop: {
                          if let catalogDrag { updateCatalogPreview(catalogDrag) }
                          refreshInstalledEffectDrop()
                      },
                      clearSelection: { selectMixerChannel(nil, master: false) },
                      moveTracks: moveMixerTracks,
                      reorderSubtracks: reorderMixerSubtracks,
                      reorderReturns: { requestTrackEdit(.init(operation: .reorderReturns, selection: $0)) },
                      sourceScroll: $mixerSourceScroll, returnScroll: $mixerReturnScroll,
                      faderHeight: $mixerFaderHeight, sendSlots: sendSlots, effectSlots: effectSlots) { row, ancestors, fader, gutter in
            let tint = row.map { mixerHeaderTint($0.color) } ?? trackBackground.mix(with: .primary, by: 0.09)
            mixerStrip(row, tracks: tracks, returns: returns, ancestors: ancestors, tint: tint,
                       fader: fader, gutter: gutter, sendSlots: sendSlots)
        }
        .background {
            WorkspaceZoomInput(secondaryClick: { point in
                let target = mixerDropArea.target(at: CGPoint(x: timelineFrame.minX + point.x, y: timelineFrame.minY + point.y))
                switch target {
                case .track(let id) where !selectedTracks.contains(id): selectMixerChannel(id)
                case .master: selectMixerChannel(nil)
                default: break
                }
            }, cancelGesture: effectKnobSession.cancel, escape: handleEscape) { _, _ in false }
        }
    }

    private func moveMixerTracks(_ tracks: [UUID], _ drop: MixerTrackDrop) {
        guard canEditTracks, catalogDrag == nil else { return }
        let boundary: Int
        if let before = drop.before {
            guard let index = previewTracks.firstIndex(where: { $0.id == before }) else { return }
            boundary = index
        } else {
            boundary = previewTracks.count
        }
        guard let preview = SoundDeskProject.Track.moving(Set(tracks), to: boundary, parent: drop.parent,
                                                         in: previewTracks) else { return }
        requestTrackEdit(.init(operation: .move, selection: tracks, parent: drop.parent, before: drop.before),
                         preview: preview, expand: drop.parent)
    }

    private func reorderMixerSubtracks(_ track: UUID, _ subtracks: [UUID], _ index: Int) {
        guard canEditTracks, catalogDrag == nil else { return }
        requestTrackEdit(.init(operation: .reorderSubtracks, selection: subtracks, trackId: track, index: index))
    }

    private func mixerEffects(_ id: SoundDeskProject.Row.ID?, tracks: [UUID: SoundDeskProject.Track]) -> [SoundDeskProject.Effect] {
        guard let id else { return currentProject.master.effects ?? [] }
        let track = tracks[id.track]
        if let subtrack = id.subtrack {
            return track?.beat?.subtracks.first { $0.id == subtrack }?.effects ?? []
        }
        return track?.effects ?? []
    }

    private func mixerStrip(_ row: SoundDeskProject.Row?, tracks: [UUID: SoundDeskProject.Track],
                            returns: [SoundDeskProject.Track], ancestors: [Color], tint: Color,
                            fader: CGFloat, gutter: CGFloat, sendSlots: Int, inspector: Bool = false) -> some View {
        let id = row?.id
        let name = row?.name ?? "Master"
        let track = id.flatMap { tracks[$0.track] }
        let destination = row.map { _ in
            if id?.subtrack != nil { return track?.name ?? "Master" }
            return track?.groupId.flatMap { tracks[$0]?.name } ?? "Master"
        }
        let gain = id.flatMap { trackGain[$0] } ?? row?.mix.gainDb ?? (row == nil ? masterGain ?? currentProject.master.gainDb : 0)
        let selected = id.map(selectedTracks.contains) ?? mixerMasterSelected
        let meter = id.map { $0.subtrack ?? $0.track }
        let effects = mixerEffects(id, tracks: tracks)
        let sends = id?.subtrack == nil && track?.kind != "return" ? track?.sends ?? [] : []
        let available = canEditTimelineControls && catalogDrag == nil
        let acceptsEdits = canEditTracks && catalogDrag == nil
        return MixerStrip(name: name, destination: destination, ancestors: ancestors,
                                  headerTint: tint, panel: trackBackground, selected: selected,
                                  dropTarget: (installedEffectTarget ?? catalogUnitTarget) == CatalogUnitTarget(row: id),
                                  accent: accent, border: trackBorder, rail: levelRailColor,
                                  faderHeight: fader, gutter: gutter, editable: available,
                                  acceptsEdits: acceptsEdits, gain: gain,
                                  gainChanged: { value in
                                      guard canEditTracks, catalogDrag == nil else { return }
                                      if let id {
                                          trackGain[id] = value
                                          submitAudio(playback.mix(id, TimelineAudioGain, value))
                                      } else {
                                          masterGain = value
                                          submitAudio(playback.setMasterGain(value))
                                      }
                                  }, gainGesture: { submitAudio(playback.groupHistory(begin: $0)) },
                                  levels: {
                                      if let meter { return playbackReadings.tracks[meter] ?? .init() }
                                      return playbackReadings.master
                                  }, resetPeaks: { submitAudio(playback.resetMeter(for: meter)) },
                                  select: {
                                      if !inspector {
                                          if let id { selectTrackFromPanel(id, mixer: true) }
                                          else { selectMixerChannel(nil) }
                                      }
                                  }, sendSlots: sendSlots, effectCount: effects.count, sendCount: sends.count) {
            if inspector {
                Label(name, systemImage: row?.icon ?? "speaker.wave.2")
                    .font(.system(size: 11, weight: .semibold))
                    .lineLimit(1)
            } else if let row {
                HStack(spacing: 2) {
                    if row.canExpand {
                        disclosure(row, collapsed: collapsedTracks.contains(row.id.track)).stripDragControl()
                    }
                    trackName(row, inMixer: true)
                }
            } else {
                Button { selectMixerChannel(nil) } label: {
                    Label("Master", systemImage: "speaker.wave.2")
                        .font(.system(size: 11, weight: .semibold))
                        .frame(maxWidth: .infinity)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Select Master")
            }
        } input: {
            Group {
                if let row, row.canArm, row.icon == "waveform" {
                    inputPicker(row, label: "Input", compact: true)
                        .labelsHidden()
                        .help("Recording input channels")
                        .accessibilityLabel("Recording input for \(row.name)")
                } else if let row, row.id.subtrack == nil, let track, track.kind == "midi" {
                    UnitMenu(title: "MIDI Input for \(row.name)", value: "MIDI Input",
                             drawsSurface: false, fillsWidth: true) {
                        midiInputChoices(track)
                    }
                } else {
                    UnitPicker(title: "Input for \(name)", selection: .constant("None"), options: ["None"],
                               drawsSurface: false, fillsWidth: true) { $0 }
                        .labelsHidden()
                        .disabled(true)
                }
            }
            .controlSize(.small)
            .tint(.primary)
            .disabled(!available)
            .allowsHitTesting(acceptsEdits)
        } effects: {
            let target = CatalogUnitTarget(row: id)
            MixerEffectsStack(effects: effects, catalog: catalogLibrary.effects,
                              accent: accent, editable: available) { effect, enabled in
                guard canEditTracks, catalogDrag == nil else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [], track: target.track,
                                                      effect: .init(operation: .power, id: effect, enabled: enabled))))
            } focus: { effect in
                guard canTogglePanels, canEditTracks, catalogDrag == nil else { return }
                selectMixerChannel(id, extend: false)
                savedLowerPane = LowerPane.effects.rawValue
                revealTransferredEffects = (target, [effect])
            } add: { entry in
                guard canEditTracks, catalogDrag == nil else { return }
                addCatalogUnits(.effects, entries: [entry], row: id)
            } replace: { effect, entry in
                guard canEditTracks, catalogDrag == nil else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [entry], track: target.track,
                                                      replaceEffect: effect)))
            } reorder: { effect, before in
                guard canEditTracks, catalogDrag == nil else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [], track: target.track, before: before,
                    transfer: .init(track: target.track, owner: nil, ids: [effect], duplicate: false))))
            }
            .disabled(!available)
            .allowsHitTesting(acceptsEdits)
        } rack: {
            if let row, row.id.subtrack == nil, let track, track.kind != "return" {
                MixerSendRack(sends: sends, returns: returns,
                                      accent: accent, rail: levelRailColor) {
                    guard canEditTracks, catalogDrag == nil else { return }
                    requestTrackEdit(.init(operation: .send, trackId: row.id.track, send: $0))
                }
                .disabled(!available)
                .allowsHitTesting(acceptsEdits)
            }
        } pan: {
            if let row {
                mixerPan(row)
                    .disabled(!available)
                    .allowsHitTesting(acceptsEdits)
            }
        } footer: {
            if let row {
                trackControls(row, adjustsMix: available)
                    .disabled(!available && !recording)
                    .allowsHitTesting(acceptsEdits || recording && appearsActive && catalogDrag == nil)
            }
        }
        .contextMenu { if !inspector, let row, trackRename?.matches(row.id, in: .trackHeader) != true { trackContextMenu(row) } }
    }

    private func mixerPan(_ row: SoundDeskProject.Row) -> some View {
        let pan = trackPan[row.id] ?? row.mix.pan ?? 0
        let commit: (Double) -> Void = { value in
            guard canEditTracks, catalogDrag == nil else { return }
            trackPan[row.id] = value
            submitAudio(playback.mix(row.id, TimelineAudioPan, value))
        }
        return VStack(spacing: 0) {
            TrackKnob(kind: .pan, trackName: row.name, accent: accent, railColor: levelRailColor,
                              value: Binding(get: { trackPan[row.id] ?? row.mix.pan ?? 0 },
                                             set: { trackPan[row.id] = $0 }), onCommit: commit)
            MixerNumber(label: "Pan for \(row.name)", value: pan, style: .pan, commit: commit)
                .frame(width: 49)
        }
    }

    private func selectMixerChannel(_ id: SoundDeskProject.Row.ID?, master: Bool = true, extend: Bool = true) {
        finishTrackRename()
        guard let id else {
            if master { setTrackSelection([], master: true) }
            else {
                mixerMasterSelected = false
                selectedTracks.removeAll()
            }
            return
        }
        let matchingScope = selectedTracks.allSatisfy { selected in
            if id.subtrack != nil { return selected.track == id.track && selected.subtrack != nil }
            return selected.subtrack == nil
        }
        var selection = selectedTracks
        if extend && extendsSelection && matchingScope { toggleSelection(id, in: &selection) }
        else { selection = [id] }
        setTrackSelection(selection)
        recordingTrack = id
    }

    private var instrumentBody: some View {
        let row = catalogSelectedRow?.id
        let track = row?.subtrack ?? row?.track
        return HStack(spacing: 0) {
            instrumentTracks
            Rectangle().fill(trackBorder).frame(width: 1)
            InstrumentView(instrument: selectedInstrument, assets: catalogAssets, waveforms: sourceWaveforms,
                                   sampleRate: currentProject.sampleRateHz, tempo: currentProject.tempoBpm ?? 120,
                                   components: catalogLibrary.components,
                                   midi: row?.subtrack == nil, page: $instrumentPage,
                                   background: laneBackground, stripBackground: trackBackground,
                                   border: trackBorder, accent: accent, railColor: levelRailColor,
                                   editable: canEditTimelineControls && appearsActive, editPending: !canEditTracks,
                                   modulationRevision: modulationRevision, sidechainPlayback: playback,
                                   levels: { playbackReadings.layers[$0] ?? .init() },
                                   plotPosition: { playbackReadings.instrumentPlots[$0] },
                                   modulationIndicator: { playbackReadings.instrumentDisplay.controls[$0] },
                                   hostedIndicator: { playbackReadings.instrumentDisplay.hosted[$0]?[$1] },
                                   grainPositions: { playbackReadings.instrumentDisplay.grains[$0] },
                                   resetMeter: { if let track { submitAudio(playback.resetLayerMeter($0, track: track)) } },
                                   knobSession: effectKnobSession, preview: { edit in
                guard edit == nil || canEditTracks else { return }
                playback.previewEffect(edit.map { .init(kind: .components, entries: [], track: track, instrument: $0) })
            }, commit: { edit in
                guard canEditTracks, track != nil else { return false }
                let change = SoundDeskPlayback.TimingChange.catalogUnits(.init(kind: .components, entries: [],
                                                                             track: track, instrument: edit))
                requestTimingEdit(change)
                return pendingTimingEdit?.change == change
            }, addComponent: { component, owner in
                guard canEditTracks, let row else { return }
                addCatalogUnits(.components, entries: [component], row: row, owner: owner)
            }, loadModulation: { component, owner in
                guard let track else { return nil }
                return await playback.instrumentModulation(component, owner: owner, track: track)
            }, audioDrop: { layer, url, replace in
                if canEditTimeline, let track { loadLayerSample(track, layer, url, nil, replace) }
            }, audioDropEnabled: canEditTimeline,
               sampleClipTarget: samplerClipDrag.flatMap { samplerDropFrame.contains($0.point) ? $0.layer : nil },
               reportSampleDropFrame: { layer, frame in
                if samplerClipDrag?.layer == layer { samplerDropFrame = frame }
            }, canTransferComponents: { drop in
                guard canEditTracks, let track else { return false }
                return playback.canTransferComponents(drop, track: track)
            }, effectDropTabs: instrumentEffectTabs,
               effectDropLayer: installedEffectTarget?.insertion == nil
                   ? installedEffectTarget?.owner ?? catalogUnitTarget?.owner : nil,
               catalogGhost: catalogComponentGhost) { layer in
                effectsLane(layer: layer)
                    .simultaneousGesture(TapGesture().onEnded { instrumentTrackEffectsTarget = false })
            }
            .id(track)
            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { instrumentPanelFrame = $0 }
        }
        .coordinateSpace(.named(Self.timelineCoordinates))
        .onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { inputGeometry.height = $0 }
        .background {
            WorkspaceZoomInput(secondaryClick: selectTrackForContextMenu, cancelGesture: effectKnobSession.cancel,
                              escape: handleEscape) { action, point in
                guard point.x < headerWidth, case .tracks(let factor) = action else { return false }
                trackSize = min(WorkspaceZoom.trackHeightRange.upperBound,
                                max(WorkspaceZoom.trackHeightRange.lowerBound, trackSize + log2(factor)))
                return true
            }
        }
    }

    private var instrumentTracks: some View {
        let tracks = trackMovePreview?.tracks ?? pendingTrackMove?.tracks ?? previewTracks
        let rows = project.visibleRows(collapsed: collapsedTracks, in: tracks)
        return VStack(spacing: 0) {
            trackToolbar.frame(height: rulerHeight)
            Rectangle().fill(trackBorder).frame(height: 1)
            ScrollView(.vertical) {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                        let belowDepth = rows.indices.contains(index + 1) ? rows[index + 1].depth : 0
                        trackHeader(row, separatorDepth: min(row.depth, belowDepth),
                                    isCollapsed: collapsedTracks.contains(row.id.track))
                            .modifier(trackRowPosition(row, index: index, inStack: true))
                    }
                }
                .animation(trackStackAnimation, value: rows.map(\.id))
                .frame(width: headerWidth, height: CGFloat(rows.count) * rowHeight, alignment: .top)
                .overlay(alignment: .topLeading) {
                    if let guide = trackDropGuide(in: rows) {
                        Rectangle().fill(accent.opacity(guide.height > 2 ? 0.22 : 1))
                            .frame(width: min(headerWidth - guide.minX, guide.width), height: guide.height)
                            .offset(x: guide.minX, y: guide.minY)
                            .allowsHitTesting(false)
                    }
                }
            }
            .scrollPosition($verticalScrollPosition)
            .onScrollGeometryChange(for: CGFloat.self, of: { $0.contentOffset.y }) { _, value in
                verticalOffset = max(0, value)
                if let trackDragPointer { updateTrackMovePreview(at: trackDragPointer) }
                refreshInstalledEffectDrop()
            }
            .onScrollGeometryChange(for: CGFloat.self, of: { max(0, $0.contentSize.height - $0.containerSize.height) }) { _, value in
                inputGeometry.verticalScrollLimit = value
            }
            .background { OverlayScrollers().accessibilityHidden(true) }
            .contextMenu { trackCreationContextMenu(parent: nil) }
            Rectangle().fill(trackBorder).frame(height: 1)
            masterRow
        }
        .frame(width: headerWidth)
        .background(trackBackground)
    }

    private func arrangementWorkspace(width: CGFloat) -> some View {
        let gap = frameLayout.visible ? frameLayout.width : 1
        let maximum = max(minimumCatalogWidth, min(560, width - gap - 320))
        let preferred = min(maximum, max(minimumCatalogWidth, savedCatalogWidth))
        let delta = catalogResizeCancelled ? 0 : catalogResize ?? 0
        let catalogWidth = catalogVisible ? min(maximum, max(minimumCatalogWidth, preferred + delta)) + gap : 0
        let inspectorWidth = min(240, max(0, width - catalogWidth - 350))
        return HStack(spacing: 0) {
            if catalogVisible {
                catalogSidebar.frame(width: min(maximum, max(minimumCatalogWidth, preferred + delta)))
                    .soundDeskCard(corners: frameLayout.corners, visible: frameLayout.visible)
                catalogDivider(preferred: preferred, maximum: maximum, gap: gap)
            }
            HStack(alignment: .top, spacing: 0) {
                Group {
                    switch workspace {
                    case .timeline: timelineBody
                    case .instrument: instrumentBody
                    case .mixer: mixerBody
                    }
                }
                .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) {
#if os(macOS)
                    inputGeometry.pane = $0
#else
                    timelineFrame = $0
#endif
                }
                if let inspector = visibleInspector, inspectorWidth > 0 {
                    Rectangle().fill(trackBorder).frame(width: 1)
                    VStack(alignment: .leading, spacing: 0) {
                        EditorSidebarHeader(title: inspector.rawValue) { EmptyView() }
                            .frame(height: rulerHeight)
                        Rectangle().fill(trackBorder).frame(height: 1)
                        switch inspector {
                        case .clips:
                            // The inspector owns its available space. Changes to the form's
                            // ideal height must not lay out every Timeline clip again.
                            GeometryReader { _ in clipInspector(editor: false) }
                        case .mixer: trackMixerInspector
                        }
                    }
                    .frame(width: inspectorWidth)
                    .frame(maxHeight: .infinity, alignment: .top)
                    .background(trackBackground)
                }
            }
            .soundDeskCard(corners: frameLayout.corners, visible: frameLayout.visible)
        }
    }

    private var visibleInspector: Inspector? {
        switch workspace {
        case .timeline: timelineInspector
        case .instrument: instrumentMixerVisible ? .mixer : nil
        case .mixer: nil
        }
    }

    private func inspectorBinding(_ inspector: Inspector) -> Binding<Bool> {
        Binding(get: { visibleInspector == inspector }, set: { visible in
            guard canTogglePanels else { return }
            if workspace == .timeline { timelineInspector = visible ? inspector : nil }
            else if workspace == .instrument, inspector == .mixer { instrumentMixerVisible = visible }
        })
    }

    private var arrangementHeight: CGFloat {
        arrangementExpanded ? TimelineArrangement.height(lanes: visibleArrangementLanes) : 0
    }

    private var arrangementVisibility: TimelineArrangementVisibility {
        .init(expanded: Binding(get: { arrangementExpanded }, set: { expanded in
            guard canTogglePanels else { return }
            arrangementExpanded = expanded
            if !expanded { arrangementSelection.removeAll() }
        }), visible: { lane in
            Binding(get: { visibleArrangementLanes.contains(lane) }, set: { visible in
                guard canTogglePanels else { return }
                if visible { visibleArrangementLanes.insert(lane) }
                else {
                    visibleArrangementLanes.remove(lane)
                    arrangementSelection = arrangementSelection.filter { $0.lane != lane }
                }
            })
        })
    }

    private var canTogglePanels: Bool {
        !documentExclusive && !arrangementDragging && clipDrag == nil && trackDragSelection == nil
            && returnDrag?.held != true && catalogDrag == nil && installedEffectDrag == nil
            && !lowerEditorGestureActive && !beatEditorReordering && finderHover == nil && preparingFinderDrop == nil
    }

    private var workspaceCatalog: Binding<CatalogKind> {
        switch workspace {
        case .timeline: $timelineCatalog
        case .instrument: $instrumentCatalog
        case .mixer: $mixerCatalog
        }
    }

    private func catalogBinding(_ kind: CatalogKind) -> Binding<Bool> {
        Binding(get: { catalogVisible && workspaceCatalog.wrappedValue == kind }, set: { visible in
            guard canTogglePanels else { return }
            if visible { workspaceCatalog.wrappedValue = kind }
            catalogVisible = visible
        })
    }

    private func lowerPaneBinding(_ pane: LowerPane) -> Binding<Bool> {
        Binding(get: { lowerPane == pane }, set: { visible in
            guard canTogglePanels else { return }
            if visible && pane == .editor { switchWorkspace(.timeline) }
            savedLowerPane = (visible ? pane : .none).rawValue
        })
    }

    private var selectedOptionClips: [SoundDeskProject.Clip] {
        let ids = selectedClips
        guard !ids.isEmpty else { return [] }
        let pending = pendingClipPlacement
        return previewTracks.flatMap { track in
            let shown = pending?.track(over: track, destination: nil) ?? track
            return shown.clips.filter { ids.contains($0.id) }
        }
    }

    private func audioOptions(_ clips: [SoundDeskProject.Clip]) -> [SoundDeskProject.Clip] {
        clips.filter { clip in catalogAssets.contains { $0.id == clip.assetId && $0.catalogType == "Audio" } }
    }

    private func clipInspector(editor: Bool, focus: SoundDeskProject.Clip? = nil) -> ClipInspector {
        let clips = selectedOptionClips
        let audio = audioOptions(clips)
        let primary = primaryClipID
        let clip = editor ? audio.first { $0.id == focus?.id } : (clips.first { $0.id == primary } ?? clips.first)
        let drag = activeMarquee
        let source = analysisSource
        let targets = editor ? audio : clips
        let inspector = ClipInspector(clips: targets, audio: audio, clip: clip, marquee: drag,
            editor: editor, tracks: previewTracks, assets: catalogAssets,
            editable: canEditLowerEditor, source: source, shiftHeld: shiftHeld,
            border: trackBorder, background: trackBackground,
            analyze: { await playback.analyzeAudio($0) },
            edit: { edit in
                guard drag == nil, clip != nil, canEditLowerEditor, analysisSource == source, primaryClipID == primary,
                      (visibleInspector != .clips) == editor,
                      !editor || (lowerPane == .editor && selectedEditorClip?.id == clip?.id),
                      (editor ? audioOptions(selectedOptionClips) : selectedOptionClips) == targets else { return }
                editClipOptions(edit)
            }, reportError: { playbackError = $0 })
#if WORKFLOW_EVIDENCE
        if workflowScenario?.selectionPanels != nil {
            var observed = inspector
            observed.workflowDisplay = displaySnapshot
            return observed
        }
#endif
        return inspector
    }

    private var trackMixerInspector: some View {
        let tracks = Dictionary(uniqueKeysWithValues: previewTracks.map { ($0.id, $0) })
        let returns = previewTracks.filter { $0.kind == "return" }
        let rows = project.visibleRows(collapsed: [], in: previewTracks)
        let primary = rows.first { $0.id == recordingTrack && selectedTracks.contains($0.id) }
            ?? rows.first { selectedTracks.contains($0.id) }
        let parentID = primary.flatMap { row in
            row.id.subtrack != nil ? row.id.track : tracks[row.id.track]?.groupId
        }
        let parent = parentID.flatMap { id in rows.first { $0.id.track == id && $0.id.subtrack == nil } }
        let sendSlots = [primary, parent].compactMap { $0?.id }.filter { $0.subtrack == nil }
            .map { tracks[$0.track]?.sends?.count ?? 0 }.max() ?? 0
        let master = mixerMasterSelected
        return VStack(alignment: .leading, spacing: 0) {
            if primary != nil || master {
                GeometryReader { geometry in
                    let fader = CGFloat(MixerStripMetrics.boundedFaderHeight(mixerFaderHeight))
                    ScrollView([.horizontal, .vertical]) {
                        HStack(alignment: .bottom, spacing: 0) {
                            if let primary {
                                inspectorStrip(primary, tracks: tracks, returns: returns, fader: fader, sendSlots: sendSlots)
                                Rectangle().fill(trackBorder).frame(width: 1)
                            }
                            inspectorStrip(parent, tracks: tracks, returns: returns, fader: fader, sendSlots: sendSlots)
                        }
                        .frame(minHeight: max(0, geometry.size.height))
                        .overlay(alignment: .bottom) {
                            MixerResizeHandle(fader: fader, height: $mixerFaderHeight)
                        }
                    }
                    .background { OverlayScrollers().accessibilityHidden(true) }
                }
            } else {
                Text("Select a track").font(.caption).foregroundStyle(.secondary)
                    .padding(.horizontal, 10).frame(height: 30)
                Spacer(minLength: 0)
            }
        }
        .background(trackBackground)
    }

    private func inspectorStrip(_ row: SoundDeskProject.Row?, tracks: [UUID: SoundDeskProject.Track],
                                returns: [SoundDeskProject.Track], fader: CGFloat, sendSlots: Int) -> some View {
        let tint = row.map { color($0.color).opacity(0.44) } ?? trackBackground.mix(with: .primary, by: 0.09)
        return mixerStrip(row, tracks: tracks, returns: returns, ancestors: [], tint: tint,
                          fader: fader, gutter: 6, sendSlots: sendSlots, inspector: true)
            .frame(width: 119)
    }

    var body: some View {
        GeometryReader { space in
            let maximum = max(140, min(space.size.height - 155, space.size.height * 0.64))
            let initialHeight = project.display?.timelineEditorHeightPoints
                ?? SoundDeskDefaults.shared.timelineDisplay.timelineEditorHeightPoints
            let stored = savedEditorHeight > 0 ? savedEditorHeight : initialHeight
            let preferred = min(maximum, max(140, stored))
            let height = min(maximum, max(140, preferred - (editorResizeCancelled ? 0 : editorResize ?? 0)))
            VStack(spacing: 0) {
                arrangementWorkspace(width: space.size.width).frame(maxHeight: .infinity)
                if lowerPane != .none {
                    if lowerPane == .editor {
                        editorDivider(preferred: preferred, maximum: maximum)
                    } else {
                        Color.clear.frame(height: lowerPaneGap)
                            .overlay { if !frameLayout.visible { Rectangle().fill(trackBorder).frame(height: 1) } }
                    }
                    Group {
                        if lowerPane == .editor {
                            if editorViewportsReady {
                                SoundDeskLiveView { lowerEditorPane }
                                    .environment(\.editorFitRequest, $editorFitRequest)
                            }
                        } else {
                            effectsLane()
                                .simultaneousGesture(TapGesture().onEnded {
                                    if workspace == .instrument { instrumentTrackEffectsTarget = true }
                                })
                        }
                    }
                    .frame(height: lowerPane == .effects ? TimelineLaneMetrics.height : height)
                    .soundDeskCard(corners: frameLayout.corners, visible: frameLayout.visible)
                }
            }
        }
#if os(iOS)
        .overlay {
            if let drag = catalogDrag, showsCatalogLabel(drag), let entry = drag.entries.first,
               let name = catalogLibrary.folders(in: drag.kind, assets: catalogAssets)
                .lazy.flatMap(\.entries).first(where: { $0.id == entry })?.name {
                let origin = timelineFrame.origin
                CatalogDragPreview(title: name, kind: drag.kind, count: drag.entries.count,
                                   background: trackBackground, border: trackBorder) {
                    CGPoint(x: drag.point.x + origin.x, y: drag.point.y + origin.y)
                }
            }
        }
#endif
        .environment(\.soundDeskKnobSession, effectKnobSession)
#if os(macOS)
        .environment(\.unitDeleteInput, unitDeleteInput)
#endif
        .onChange(of: editorResize == nil) { _, idle in
            if idle { editorResizeCancelled = false }
        }
        .onChange(of: lowerPane, initial: true) { previous, pane in
            if pane != .editor {
                lowerEditorTrack = nil
                midiNoteClipboardFocused = false
                beatEditorHeaderFocused = false
                beatEditorReordering = false
            }
            switch pane.focus(after: previous, inTimeline: workspace == .timeline) {
            case .timeline:
                clipKeyboardScope = .timeline
                keyboardFocus = .timeline
            case .editor: focusLowerEditor()
            case nil:
                if previous == .editor || pane == .effects {
                    clipKeyboardScope = nil
                    keyboardFocus = nil
                }
            }
        }
        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { inputGeometry.clipDropRoot = $0 }
        .background {
#if os(macOS)
            WorkspaceZoomInput(primaryClick: { _ in
                if case .trackHeader = clipKeyboardScope { clipKeyboardScope = nil }
                if trackPanelFocus != nil { trackPanelFocus = nil }
                cancelSamplerClipDrag()
            }, primaryDrag: routeSamplerClipDrag, delete: { unmodified in
                if unitDeleteInput.handle(unmodified: unmodified) {
#if WORKFLOW_EVIDENCE
                    displaySnapshot.workflowUnitDeletes += 1
#endif
                    return true
                }
                return workspace == .timeline && deleteTimelineSelection(unmodified: unmodified)
            }, keyDown: handleTrackHeaderKey) { _, _ in false }
#else
            WorkspaceZoomInput { _, _ in false }
#endif
        }
        .onChange(of: keyboardFocus) { _, focus in
            if focus == .editor { clipKeyboardScope = .editor }
        }
        .onChange(of: catalogResize == nil) { _, idle in
            if idle { catalogResizeCancelled = false }
        }
#if os(macOS)
        .onModifierKeysChanged(mask: [.shift, .option, .command]) { _, modifiers in
            updateModifiers(shift: modifiers.contains(.shift), option: modifiers.contains(.option),
                            command: modifiers.contains(.command))
        }
#else
        .gesture(TouchInput())
        .onChange(of: SoundDeskInput.shared.modifiers) { _, modifiers in
            updateModifiers(shift: modifiers.contains(.shift), option: modifiers.contains(.option),
                            command: modifiers.contains(.command))
        }
#endif
        .onChange(of: marqueeInputAvailable) { _, available in
            if !available, case .marquee = selectionDrag?.mode { cancelSelectionDrag() }
        }
        .onChange(of: draggingClip) { _, active in
            if !active {
                cancelSelectionDrag()
                cancelledClipDrag = false
            }
        }
        .onChange(of: rulerPointer == nil) { _, inactive in
            if inactive { rulerSnapFeedback.reset() }
        }
        .onChange(of: draggingTrack) { _, active in
            if !active {
                cancelledTrackDrag = false
                clearTrackDrag()
            }
        }
        .onChange(of: appearsActive) { _, active in
            if active {
                SoundDeskPasteboard.shared.refresh()
                updateInputMonitoring()
            } else {
                playback.releaseMIDIOnFocusLoss()
                cancelSelectionDrag()
                cancelClipDrag()
                cancelTrackDrag()
                cancelCatalogDrag()
                endInstalledEffectDrag()
                cancelledInstalledEffect = nil
                finishTrackRename()
                arrangementCancellation += 1
            }
        }
        .onChange(of: midiTargets, initial: true) { _, targets in playback.setMIDITargets(targets) }
        .onChange(of: audioMonitorRoutes, initial: true) { _, routes in
#if WORKFLOW_EVIDENCE
            displaySnapshot.workflowInputMonitors = Set(routes.map(\.track))
#endif
            updateInputMonitoring()
        }
        .onChange(of: arrangementSelection) { _, selection in
            if !selection.isEmpty {
                selectedTracks.removeAll()
                selectedClips.removeAll()
                timeRange = nil
            }
        }
        .onChange(of: selectedTracks) { _, selection in
            if !selection.isEmpty { mixerMasterSelected = false }
            catalogComponentLayer = nil
            instrumentPage = samplerClipDrag.map { .layer($0.layer) } ?? .all
#if WORKFLOW_EVIDENCE
            if let unitCase = workflowScenario?.unitCase {
                instrumentPage = unitCase.instrumentPage
            }
#endif
            instrumentTrackEffectsTarget = false
            playback.auditionChord(nil, on: nil)
        }
        .onChange(of: instrumentPage) { _, _ in instrumentTrackEffectsTarget = false }
        .onChange(of: meteredInstrument, initial: true) { _, track in
            playback.monitorInstrument(track)
            playbackReadings.layers = [:]
            playbackReadings.instrumentPlots = [:]
            playbackReadings.instrumentDisplay = .init()
        }
#if os(macOS)
        .toolbar {
            ToolbarItem(placement: .navigation) {
                HStack(spacing: 8) {
                    catalogToggle
                    projectReadout
                    Divider().frame(height: 20)
                    transportControls
                }
            }
            .sharedBackgroundVisibility(.hidden)

            ToolbarSpacer(.flexible, placement: .primaryAction)

            ToolbarItem(placement: .primaryAction) {
                WorkspaceToolbarControls {
                    switch workspace {
                    case .mixer: mixerBankControls
                    case .timeline:
                        HStack(spacing: 10) {
                            timelinePanelControls
                            Divider().frame(height: 20)
                            displayControls
                        }
                    case .instrument:
                        HStack(spacing: 10) {
                            glassControls {
                                toolbarPanelToggle(Inspector.mixer.rawValue, icon: Inspector.mixer.icon,
                                                   visible: inspectorBinding(.mixer), position: .leading)
                            }
                            .toggleStyle(.button)
                            Divider().frame(height: 20)
                            HStack(spacing: 4) {
                                Image(systemName: "arrow.up.and.down").accessibilityHidden(true)
                                ZoomSlider(value: $trackSize, range: WorkspaceZoom.trackHeightRange, label: "Track height",
                                           accent: accent, increment: WorkspaceZoom.trackHeightStep,
                                           pointerValue: WorkspaceZoom.trackHeightAtPointer)
                                    .frame(width: 64)
                            }
                            .padding(.horizontal, 8)
                            .background(.quaternary, in: .capsule)
                        }
                    }
                }
            }
            .sharedBackgroundVisibility(.hidden)
        }
#else
        .safeAreaInset(edge: .top, spacing: 0) {
            TouchToolbarLayout(windowed: !frameLayout.fullScreen, gap: 4) {
                HStack(spacing: 10) { catalogToggle; projectReadout }
                playbackButtons
                HStack(spacing: 4) {
                    SoundDeskLiveView { positionReadout }
                    Divider().frame(height: 20)
                    timingToggles
                    SoundDeskLiveView { timingReadout }
                }
                HStack(spacing: 4) {
                    projectControls
                    historyButtons.fixedSize(horizontal: true, vertical: false)
                }
                .layoutValue(key: TouchToolbarLayout.TrailingGroup.self, value: true)
                .layoutValue(key: TouchToolbarLayout.FitsRemainingWidth.self, value: true)
            }
            .padding(.horizontal, 10)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            TouchToolbarLayout(windowed: false) {
                workspaceButtons
                if workspace == .mixer {
                    mixerBankControls
                } else {
                    timelinePanelControls
                    displayControls.layoutValue(key: TouchToolbarLayout.TrailingGroup.self, value: true)
                }
            }
            .padding(.horizontal, 10)
        }
#endif
        .onChange(of: project.projectId) { _, _ in
            if selectionDrag != nil {
                resetSelectionDrag()
                restingSelection = .init(ids: [], primary: nil)
                clipHighlights.display([])
            }
        }
        .onChange(of: project.transport.playheadFrame, initial: true) { _, frame in
            playbackReadings.frame = frame
            cancelSelectionDrag()
            restoreDisplay(project.display)
            previewTracks = project.tracks
            catalogAssets = project.assets
            catalogLibrary = SoundDeskPlayback.catalogs()
            engineTrackIDs = Set(project.tracks.map(\.id))
            restoreTrackControls(project.tracks)
            restoreLoop(from: project)
        }
#if WORKFLOW_EVIDENCE
        .onChange(of: workflowScenario, initial: true) { _, scenario in
            defer {
                workflowRequestedEdit = scenario?.effects == nil ? scenario?.editing : nil
                displaySnapshot.workflowAppliedScenario = scenario
            }
            guard let scenario else { return }
            // The Effects Lane consumes these actions without changing workspace selection.
            if scenario.effects != nil { return }
            if let action = scenario.samplerClipAction {
                switch action {
                case .moveInTimeline(let clipID):
                    previewSamplerFixtureMove(clipID)
                case .begin:
                    handoffSamplerFixtureMove()
                case .hover, .release:
                    if !samplerDropFrame.isNull {
                        let point = CGPoint(x: samplerDropFrame.midX, y: samplerDropFrame.midY)
                        updateSamplerClipDrag(at: point, ended: action == .release)
                    }
                }
                return
            }
            switch scenario.workspace {
            case .timeline: switchWorkspace(.timeline)
            case .instrument: switchWorkspace(.instrument)
            case .mixer: switchWorkspace(.mixer)
            }
            mixerFaderHeight = scenario.mixerFaderHeight ?? MixerStripMetrics.defaultFaderHeight
            if let size = scenario.timelineTrackSize { trackSize = size }
            catalogBinding(scenario.catalog).wrappedValue = true
            if let track = scenario.componentCatalogDrop {
                Task {
                    do {
                        try await workflowComponentCatalogDrop(track)
                        displaySnapshot.workflowComponentDrop = .success(())
                    } catch {
                        displaySnapshot.workflowComponentDrop = .failure(error)
                    }
                }
                return
            }
            if let gutterStage = scenario.groupGutter {
                if scenario.editing != nil {
                    clearTrackDrag()
                    if gutterStage == .prepare {
                        verticalScrollPosition.scrollTo(y: 0)
                        scrollPosition.scrollTo(x: 0)
                    }
                    return // The readiness observer dispatches grouping and ungrouping.
                }
                do {
                    try workflowGroupGutter(gutterStage)
                } catch {
                    FileHandle.standardError.write(Data("Timeline group gutter: \(error)\n".utf8))
                    exit(EXIT_FAILURE)
                }
                return
            }
            if let stage = scenario.clipRelease {
                workflowClipRelease(stage)
                return
            }
            if scenario.timelineSelection {
                clearSelection()
                fittingArrangement = !scenario.manualSelectionZoom
                if scenario.manualSelectionZoom { zoom = scenario.selectionPanels?.inspector == true ? 10 : 20 }
                savedLowerPane = scenario.selectionPanels?.editor == true ? LowerPane.editor.rawValue : LowerPane.none.rawValue
                timelineInspector = scenario.selectionPanels?.inspector == true ? .clips : nil
                verticalScrollPosition.scrollTo(y: 0)
                scrollPosition.scrollTo(x: 0)
                return
            }
            if let start = scenario.trackKeyboard {
                Task { await prepareTrackKeyboardFixture(start) }
                return
            }
            if scenario.editing != nil { return }
            editorPlayheadDrag = .init()
            if let frame = scenario.editorPlayheadPreview {
                editorPlayheadDrag.update(frame)
                return
            }
            if let clipID = scenario.editorClip,
               let track = previewTracks.first(where: { $0.clips.contains { $0.id == clipID } }),
               let clip = track.clips.first(where: { $0.id == clipID }) {
                if scenario.clipOptions {
                    selectClip(clip, on: .init(track: track.id))
                    savedLowerPane = LowerPane.none.rawValue
                    timelineInspector = .clips
                    return
                }
                if scenario.trackRenameLocation != nil { return }
                if timelineInspector == .clips { timelineInspector = nil }
                showLowerEditor(for: clip, track: .init(track: track.id))
                if scenario.moveEditorViewport {
                    if track.kind == "beat" { beatViewport.workflowMove += 1 }
                    else { audioViewport.workflowMove += 1 }
                }
                if scenario.timelineDropSpace {
                    displaySnapshot.workflowDropSpace = nil
                    Task {
                        do {
                            try await workflowTimelineDropSpace(clip: clip, trackID: track.id)
                            displaySnapshot.workflowDropSpace = .success(())
                        } catch {
                            displaySnapshot.workflowDropSpace = .failure(error)
                        }
                    }
                    return
                }
                if track.kind == "beat", !scenario.checkEditorFit {
                    collapsedTracks.remove(track.id)
                    verticalScrollPosition.scrollTo(edge: .bottom)
                }
                return
            }
            if let unitCase = scenario.unitCase {
                selectedTracks = [.init(track: unitCase.track)]
                instrumentPage = unitCase.instrumentPage
                return
            }
            if selectedTracks.isEmpty, let track = project.tracks.first(where: { $0.kind == "midi" }) {
                selectedTracks = [.init(track: track.id)]
            }
        }
#endif
        .onChange(of: editorViewportFolder, initial: true) { _, folder in
            if editorViewportsReady {
                rememberEditorViewports()
            } else {
                editorViewportBaseline = project.display?.editorViewports ?? .init()
                let saved = folder.map {
                    EditorViewportPreferences.load(for: $0, baseline: editorViewportBaseline,
                                                   sampleRate: Double(currentProject.sampleRateHz), beatTicksPerSecond: beatTicksPerSecond)
                } ?? editorViewportBaseline
                restoreEditorViewports(saved)
                editorViewportsReady = true
            }
        }
#if WORKFLOW_EVIDENCE
        .task(id: workflowScenario?.trackRenameLocation) {
            guard let location = workflowScenario?.trackRenameLocation, let clip = workflowScenario?.editorClip else { return }
            await prepareWorkflowSubtrackRename(clip: clip, location: location)
        }
        .onChange(of: WorkflowEditRequest(edit: workflowRequestedEdit, ready: canEditTracks), initial: true) { _, request in
            guard let edit = request.edit else {
                workflowHandledEdit = nil
                return
            }
            // The project can publish an edit before this workspace has consumed its worker reply.
            guard request.ready, workflowHandledEdit != edit else { return }
            workflowHandledEdit = edit
            performWorkflowEdit(edit)
        }
        .onChange(of: mixerMasterSelected, initial: true) { _, selected in
            displaySnapshot.workflowMasterSelected = selected
        }
        .onChange(of: workflowFixture, initial: true) { _, fixture in
            displaySnapshot.workflowFixture = fixture
        }
        .onChange(of: lowerPane == .effects ? catalogSelectedRow?.id : nil, initial: true) { _, row in
            displaySnapshot.workflowEffectsRow = row
        }
        .onChange(of: samplerDropFrame, initial: true) { _, frame in
            displaySnapshot.workflowSamplerDropFrame = frame
        }
        .onChange(of: canEditTracks, initial: true) { _, ready in
            displaySnapshot.workflowCanEditTracks = ready
        }
        .onChange(of: DisplaySnapshot.TrackKeyboardState(selection: selectedTracks,
                                                         navigationOwner: trackNavigationOwner), initial: true) { _, input in
            displaySnapshot.workflowTrackKeyboard = input
        }
        .onChange(of: beatViewport.workflowObservedY, initial: true) { _, y in
            displaySnapshot.workflowBeatOffsetY = y
        }
#endif
        .onChange(of: canEditLowerEditor && canTogglePanels, initial: true) { _, ready in
            sourceActionsAvailable(ready)
        }
        .onChange(of: loopState) {
            if reflectedLoop != loopState {
                submitAudio(playback.setLoop(loopEnabled, range: loopRange))
            }
            reflectedLoop = nil
        }
        .background { workspaceObservers }
        .onChange(of: metronomeEnabled) { submitAudio(playback.setMetronome(metronomeEnabled)) }
        .onChange(of: recordingBusy) { _, busy in recordingChanged(busy) }
        .onDisappear {
            if playback.status.recording { playback.panicMIDI() }
        }
#if !WORKFLOW_EVIDENCE
        // Screenshot fixtures use the default mono input. Playback smoke checks real devices.
        .task(id: inputDevice) {
            recordingInputChannels = 1
            let catalog = try? await AudioPreferences.Catalog.load()
            guard !Task.isCancelled, let catalog else { return }
            let device = inputDevice ?? catalog.defaultInput
            recordingInputChannels = catalog.inputChannels.first { $0.device == device }?.channels ?? 1
        }
#endif
#if targetEnvironment(simulator)
        .task {
            if CommandLine.arguments.contains("--workflow-editor-reopen") {
                await captureReopenedEditors()
            } else if CommandLine.arguments.contains("--workflow-demo"), let projectActions {
                var midiEditorTarget: ClipMenuTarget?
                await TouchWorkflow.check(playback, project: project, transport: performTransport,
                                          history: requestHistory,
                                          gain: { value in
                    masterGain = value
                    submitAudio(playback.setMasterGain(value))
                }, switchPage: { page in
                    if page == "instrument" { performTrackCommand(.addMIDI) }
                    if page == "mixer-inputs" {
                        switchWorkspace(.mixer)
                        mixerSourceScroll.scrollTo(edge: .trailing)
                    } else if page == "mixer-resize-before" || page == "mixer-resize-after" {
                        switchWorkspace(.mixer)
                        mixerFaderHeight = MixerStripMetrics.defaultFaderHeight - (page == "mixer-resize-after" ? 42 : 0)
                    } else if page == "mixer-effect-stack" {
                        switchWorkspace(.mixer)
                        mixerSourceScroll.scrollTo(edge: .leading)
                        savedLowerPane = LowerPane.none.rawValue
                    } else if page == "timeline-clip-options" || page == "timeline-audio-editor" {
                        switchWorkspace(.timeline)
                        if let track = previewTracks.first(where: { $0.kind == "audio" && !$0.clips.isEmpty }),
                           let clip = track.clips.first {
                            if page == "timeline-audio-editor" {
                                timelineInspector = nil
                                showLowerEditor(for: clip, track: .init(track: track.id))
                            } else {
                                selectClip(clip, on: .init(track: track.id))
                                savedLowerPane = LowerPane.none.rawValue
                                timelineInspector = .clips
                            }
                        }
                    } else if page == "timeline-track-height-42" || page == "timeline-track-height-22" {
                        switchWorkspace(.timeline)
                        trackSize = page == "timeline-track-height-42" ? 1 : 0
                        scrollPosition.scrollTo(x: 0)
                    } else {
                        switchWorkspace(page == "mixer" ? .mixer : page == "instrument" ? .instrument : .timeline)
                        if page == "timeline" { trackSize = project.display?.trackHeight?.value ?? SoundDeskDefaults.shared.timelineDisplay.trackHeight.value }
                    }
                }, saveProject: projectActions.saveProject, showMIDIVelocityLane: {
                    switchWorkspace(.timeline)
                    guard let track = previewTracks.first(where: { $0.kind == "midi" && $0.clips.isEmpty }),
                          submitClipPlacement(MIDIVelocityFixture.addPattern(track: track.id)) else {
                        throw CocoaError(.fileWriteUnknown)
                    }
                    for _ in 0..<100 where pendingClipEdit != nil {
                        try await Task.sleep(for: .milliseconds(50))
                    }
                    guard let clip = previewTracks.first(where: { $0.id == track.id })?.clips.first,
                          submitClipPlacement(MIDIVelocityFixture.notes(clip: clip.id)) else {
                        throw CocoaError(.fileWriteUnknown)
                    }
                    for _ in 0..<100 where pendingClipEdit != nil {
                        try await Task.sleep(for: .milliseconds(50))
                    }
                    guard let updated = previewTracks.first(where: { $0.id == track.id })?.clips.first,
                          catalogAssets.first(where: { $0.id == updated.assetId })?.midiPattern?.notes.count == 5 else {
                        throw CocoaError(.fileReadCorruptFile)
                    }
                    showLowerEditor(for: updated, track: .init(track: track.id))
                    midiEditorTarget = .init(clip: updated, track: .init(track: track.id))
                }, pianoViewportStage: { stage in
                    switch stage {
                    case .close: savedLowerPane = LowerPane.none.rawValue
                    case .reopen: savedLowerPane = LowerPane.editor.rawValue
                    case .audio:
                        if let track = previewTracks.first(where: { $0.kind == "audio" && !$0.clips.isEmpty }),
                           let clip = track.clips.first {
                            showLowerEditor(for: clip, track: .init(track: track.id))
                        }
                    case .midi:
                        if let midiEditorTarget {
                            showLowerEditor(for: midiEditorTarget.clip, track: midiEditorTarget.track)
                        }
                    }
                }, editorViewportStage: { stage in
                    switch stage {
                    case .prepareBeat:
                        addTrack(kind: "beat")
                        for _ in 0..<100 where pendingTrackMove != nil {
                            try await Task.sleep(for: .milliseconds(50))
                        }
                        guard let track = previewTracks.last(where: { $0.kind == "beat" }) else {
                            throw CocoaError(.fileReadCorruptFile)
                        }
                        // Give the step grid enough rows to exercise vertical restoration.
                        for _ in 0..<16 {
                            guard let index = previewTracks.firstIndex(where: { $0.id == track.id }),
                                  let rows = previewTracks[index].beat?.subtracks else {
                                throw CocoaError(.fileReadCorruptFile)
                            }
                            if rows.count >= 16 { break }
                            if rows.isEmpty {
                                addBeatSubtrack(to: index)
                            } else {
                                requestTrackEdit(.init(operation: .duplicateSubtracks, selection: rows.map(\.id),
                                                       trackId: track.id))
                            }
                            for _ in 0..<100 where pendingTrackMove != nil {
                                try await Task.sleep(for: .milliseconds(50))
                            }
                        }
                        guard submitClipPlacement(.init(tracks: [], clips: [], command: .init(
                            action: .addPattern, clips: [], primary: nil, track: track.id, frame: 0
                        ))) else { throw CocoaError(.fileWriteUnknown) }
                        for _ in 0..<100 where pendingClipEdit != nil {
                            try await Task.sleep(for: .milliseconds(50))
                        }
                    case .show(let editor):
                        guard let track = previewTracks.first(where: { $0.kind == editor && !$0.clips.isEmpty }),
                              let clip = track.clips.first else { throw CocoaError(.fileReadCorruptFile) }
                        showLowerEditor(for: clip, track: .init(track: track.id))
                    case .close:
                        savedLowerPane = LowerPane.none.rawValue
                    case .move(let editor):
                        if editor == "beat" { beatViewport.workflowMove += 1 }
                        else { audioViewport.workflowMove += 1 }
                    }
                }, saveEditorViews: {
                    let result = try await playback.document(.init(operation: .save, display: savedDisplay))
                    guard result.saved == true else { throw CocoaError(.fileWriteUnknown) }
                }, readEditorViewport: { editor in
                    guard lowerPane == .editor, editorTrack?.kind == editor else { return nil }
                    if editor == "beat" { return (beatViewport.x, beatViewport.y, beatViewport.zoom) }
                    return (audioViewport.offset, audioViewport.waveformZoom, audioViewport.zoom)
                }, previewEditorPlayhead: { frame in
                    editorPlayheadDrag = .init()
                    if let frame { editorPlayheadDrag.update(frame) }
                }, groupGutter: workflowGroupGutter, checkMixerDivider: {
                    mixerDropArea.dividerAcceptsSourceAndMasterTouches()
                }, showEffect: { effect, track in
                    let row = SoundDeskProject.Row.ID(track: track, subtrack: nil)
                    selectTrack(row)
                    savedLowerPane = LowerPane.effects.rawValue
                    addCatalogUnits(.effects, entries: [effect], row: row)
                }, editEffect: { edit, track in
                    requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [], track: track, effect: edit)))
                }, effectEditsIdle: {
                    pendingTimingEdit == nil && queuedTiming == nil
                }, catalogDrop: workflowCatalogDrop, clipRelease: workflowCaptureClipRelease,
                   projectActions: projectActions)
            }
        }
#endif
        .task { await monitorPlayback() }
        .task(id: documentUpdate?.id) {
            guard let reply = documentUpdate?.reply, let revision = reply.project else { return }
            if reply.saved == true {
                editorViewportBaseline = revision.display?.editorViewports ?? .init()
                rememberEditorViewports()
            }
            if reply.processingChanged == true {
                finishHistory(.init(project: revision, error: nil, processingChanged: true))
                sourceWaveforms = await playback.takeWaveforms()
            } else {
                timingProject = revision
                modulationRevision &+= 1
                catalogAssets = revision.assets
                if reply.tracksChanged == true {
                    previewTracks = revision.tracks
                    engineTrackIDs = Set(revision.tracks.map(\.id))
                }
                if reply.waveformsChanged == true { sourceWaveforms = await playback.takeWaveforms() }
            }
        }
        .focusedSceneValue(\.soundDeskCommands, SoundDeskCommandContext(
            canPerform: canPerformTrackCommand,
            perform: performTrackCommand,
            clipLabel: { clipMenuLabel($0) },
            canPerformClip: { workspace == .timeline && canPerformClipCommand($0) },
            performClip: { if workspace == .timeline { performClipCommand($0) } },
            edit: .init(canPerform: { canPerformEdit($0) }, perform: { performEdit($0) }),
            playTitle: playing || recording ? "Pause" : "Play",
            recordTitle: recording ? "Finish recording" : "Record",
            canPerformTransport: canPerformTransport,
            performTransport: performTransport,
            loop: loopControl,
            metronome: $metronomeEnabled,
            countIn: $countInEnabled,
            showTimeline: { switchWorkspace(.timeline) },
            showInstrument: { switchWorkspace(.instrument) },
            showMixer: { switchWorkspace(.mixer) },
            panelsEnabled: canTogglePanels,
            memoryDetails: canEditTimeline && canTogglePanels ? { memoryDetailsVisible = true } : nil,
            catalog: catalogBinding,
            clipSettings: workspace == .timeline ? inspectorBinding(.clips) : nil,
            trackMixer: workspace == .mixer ? nil : inspectorBinding(.mixer),
            effectsLane: lowerPaneBinding(.effects),
            timelineEditor: workspace == .timeline ? lowerPaneBinding(.editor) : nil,
            arrangementVisibility: workspace == .timeline ? arrangementVisibility : nil,
            effects: effectsMenu,
            mixerReturns: workspace == .mixer ? $mixerReturnsVisible : workspace == .timeline ? $timelineReturnsVisible : nil,
            mixerMaster: workspace == .mixer ? $mixerMasterVisible : workspace == .timeline ? $timelineMasterVisible : nil,
            canUndo: canEditTracks && canUndo,
            canRedo: canEditTracks && canRedo,
            history: requestHistory
        ))
        .onDisappear {
            preparingFinderDrop = nil
            _ = playback.pause()
        }
        .sheet(isPresented: $memoryDetailsVisible) {
            MemoryDetailsView(playback: playback).tint(accent)
        }
        .sheet(isPresented: Binding(get: { normalizationRequest != nil }, set: {
            if !$0 { normalizationRequest = nil }
        })) {
            if let request = normalizationRequest {
                NormalizeSheet {
                    normalizationRequest = nil
                } normalize: { options in
                    var edit = request
                    edit.normalization = options
                    normalizationRequest = nil
                    submitClipPlacement(.init(tracks: [], clips: [], command: edit))
                }
                .tint(accent)
            }
        }
        .alert("Timeline Playback", isPresented: Binding(
            get: { playbackError != nil },
            set: { if !$0 { playbackError = nil } }
        )) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(playbackError ?? "")
        }
    }

    private var lowerPaneGap: CGFloat { frameLayout.visible ? max(6, frameLayout.width) : 6 }

    private func editorDivider(preferred: CGFloat, maximum: CGFloat) -> some View {
        Color.clear
            .frame(height: lowerPaneGap)
            .overlay { if !frameLayout.visible { Rectangle().fill(trackBorder).frame(height: 1) } }
            .contentShape(Rectangle())
            .pointerStyle(pointerStyle(for: .resizeUpDown))
            .gesture(DragGesture(minimumDistance: 1, coordinateSpace: .global)
                .updating($editorResize) { value, state, _ in state = value.translation.height }
                .onEnded { value in
                    if !editorResizeCancelled {
                        savedEditorHeight = min(maximum, max(140, preferred - value.translation.height))
                    }
                })
            .accessibilityLabel("\(lowerPane.title) divider")
            .accessibilityValue("\(Int(preferred.rounded())) points")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: savedEditorHeight = min(maximum, max(140, preferred + 20))
                case .decrement: savedEditorHeight = min(maximum, max(140, preferred - 20))
                @unknown default: break
                }
            }
    }

    private func catalogDivider(preferred: CGFloat, maximum: CGFloat, gap: CGFloat) -> some View {
        Rectangle().fill(frameLayout.visible ? Color.clear : trackBorder).frame(width: gap)
            .overlay {
                Color.clear.frame(width: max(8, gap))
                    .contentShape(Rectangle())
                    .pointerStyle(pointerStyle(for: .resizeLeftRight))
                    .gesture(DragGesture(minimumDistance: 1, coordinateSpace: .global)
                        .updating($catalogResize) { value, state, _ in state = value.translation.width }
                        .onEnded { value in
                            if !catalogResizeCancelled {
                                savedCatalogWidth = min(maximum, max(minimumCatalogWidth, preferred + value.translation.width))
                            }
                        })
            }
            .zIndex(1)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Catalog divider")
            .accessibilityValue("\(Int(preferred.rounded())) points")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: savedCatalogWidth = min(maximum, preferred + 20)
                case .decrement: savedCatalogWidth = max(minimumCatalogWidth, preferred - 20)
                @unknown default: break
                }
            }
    }

    // Keep aggregate selection observers out of the workspace and Timeline view bodies.
    @ViewBuilder private var workspaceObservers: some View {
        // Saving a newly attached editor's viewport must not rebuild the Timeline.
        SoundDeskLiveView {
            Color.clear
                .allowsHitTesting(false)
                .onChange(of: editorViewports) { _, _ in
                    if editorViewportsReady { rememberEditorViewports() }
                }
                .onChange(of: savedDisplay, initial: true) { _, display in
                    displaySnapshot.display = display
                }
        }
        SoundDeskLiveView {
            Color.clear
                .allowsHitTesting(false)
                .onChange(of: exportSelection, initial: true) { _, selection in
                    displaySnapshot.exportSelection.update(selection)
                }
#if WORKFLOW_EVIDENCE
                .onChange(of: currentSelection, initial: true) { _, selection in
                    displaySnapshot.workflowSelection = selection
                }
                .onChange(of: draggingClip, initial: true) { _, dragging in
                    displaySnapshot.workflowDraggingClip = dragging
                }
                .onChange(of: lowerPane == .editor ? selectedEditorClip?.id : nil, initial: true) { _, clip in
                    displaySnapshot.workflowEditorClip = clip
                }
                .onChange(of: lowerPane == .editor ? editorTrack?.kind : nil, initial: true) { _, kind in
                    displaySnapshot.workflowEditorKind = kind
                }
#endif
        }
        SoundDeskLiveView {
            Color.clear
                .allowsHitTesting(false)
                .onChange(of: trackMeterIDs, initial: true) { _, ids in
                    playbackReadings.trackMeterIDs = ids
                }
        }
    }

    private var trackMeterIDs: Set<UUID> {
        let tracks = workspace == .mixer ? previewTracks : trackMovePreview?.tracks ?? pendingTrackMove?.tracks ?? previewTracks
        let dropParent = trackMovePreview?.drop.parent ?? pendingTrackMove?.parent
        let collapsed = workspace == .timeline
            ? dropParent.map { collapsedTracks.subtracting([$0]) } ?? collapsedTracks
            : collapsedTracks
        var ids = Set((timelineRows(in: tracks, collapsed: collapsed) + timelineReturnRows(in: tracks))
            .map { $0.id.subtrack ?? $0.id.track })
        if workspace == .timeline, lowerPane == .editor, let subtracks = editorTrack?.beat?.subtracks {
            ids.formUnion(subtracks.map(\.id))
        }
        return ids
    }

    private func monitorPlayback() async {
        var waveformRevision: UInt64 = 0
        while !Task.isCancelled {
            if pluginCatalogRevision != playback.pluginCatalogRevision {
                pluginCatalogRevision = playback.pluginCatalogRevision
                catalogLibrary = SoundDeskPlayback.catalogs()
            }
            if playback.takePluginEdit(), let project = try? await playback.loadDocument() {
                timingProject = project
                modulationRevision &+= 1
                catalogAssets = project.assets
            }
            let status = playback.status
            if status.ready {
                if waveformRevision != status.waveform_revision {
                    waveformRevision = status.waveform_revision
                    sourceRevision &+= 1
                }
                if !audioReady {
                    sourceWaveforms = await playback.takeWaveforms()
                    audioReady = true
                }
                if status.frame == 0 && playbackReadings.frame != 0 && !status.playing {
                    scrollPosition.scrollTo(x: 0)
                }
                followPlayhead(status)
                if playbackReadings.frame != status.frame { playbackReadings.frame = status.frame }
                if playing != status.playing { playing = status.playing }
                if buffering != status.buffering { buffering = status.buffering }
                if canStop != status.can_stop { canStop = status.can_stop }
                if canUndo != status.can_undo { canUndo = status.can_undo }
                if canRedo != status.can_redo { canRedo = status.can_redo }
                if projectModified != status.project_modified { projectModified = status.project_modified }
                let master = playback.meter()
                if playbackReadings.master != master { playbackReadings.master = master }
                let levels = Dictionary(uniqueKeysWithValues: playbackReadings.trackMeterIDs.map {
                    ($0, playback.meter(for: $0))
                })
                if playbackReadings.tracks != levels { playbackReadings.tracks = levels }
                if let track = meteredInstrument, let instrument = selectedInstrument {
                    let layerIDs = (instrument.layers ?? []).map(\.id) + [instrument.output?.id].compactMap { $0 }
                    let levels = Dictionary(layerIDs.map { ($0, playback.layerMeter($0, track: track)) },
                                            uniquingKeysWith: { _, latest in latest })
                    if playbackReadings.layers != levels { playbackReadings.layers = levels }
                    updateInstrumentPlots(instrument, track: track)
                    let modulation = playback.instrumentDisplay(track)
                    if playbackReadings.instrumentDisplay != modulation { playbackReadings.instrumentDisplay = modulation }
                }
            }
            if canConsumeClipPlacementReply, let reply = playback.takeClipEdit() {
                finishClipEdit(reply)
                let sources = await playback.takeWaveforms()
                sourceWaveforms.merge(sources) { _, updated in updated }
            }
            if let reply = playback.takeTrackMove() {
                finishTrackEdit(reply)
            }
            if canConsumeTimingReply, let reply = await playback.takeTimingEdit() {
                finishTimingEdit(reply)
            }
            if let reply = await playback.takeHistory() {
                finishHistory(reply)
                if reply.processingChanged == true { sourceWaveforms = await playback.takeWaveforms() }
            }
            if recording != status.recording { recording = status.recording }
            if recordingReady != status.recording_ready { recordingReady = status.recording_ready }
            if recordingFinalizing != status.recording_finalizing { recordingFinalizing = status.recording_finalizing }
            if status.recording {
                recordRequested = false
                let preview = playback.takeRecordingPreview()
                if status.frame >= lastSeekFrame - UInt64(currentProject.sampleRateHz) {
                    let extent = status.frame + UInt64(currentProject.sampleRateHz) * 30
                    if recordingExtent != extent { recordingExtent = extent }
                }
                let peaks = Dictionary(uniqueKeysWithValues: frozenAudioTracks.map { ($0, playback.recordingPeak($0)) })
                playbackReadings.recording.update(frame: status.frame, preview: preview, inputPeaks: peaks)
            } else if !recordRequested {
                if !frozenAudioTracks.isEmpty { frozenAudioTracks = [] }
                playbackReadings.recording.clear()
                if recordingExtent != 0 { recordingExtent = 0 }
            }
            if let take = await playback.takeRecordingReply() {
                if take.recovered {
                    armedTracks.removeAll()
                    inputMonitors.removeAll()
                    inputRoutes.removeAll()
                    selectedTracks.removeAll()
                    selectedClips.removeAll()
                    recoveredProject(take.project, take.folder)
                }
                sourceWaveforms = await playback.takeWaveforms()
                finishHistory(.init(project: take.project, error: nil))
            }
            if let message = playback.takeError() {
                recordRequested = false
                audioUnavailable = !status.ready
                playbackError = message
            }
            finishTempoHistoryIfReady()
            scrollDuringLaneDrag()
            let dragging = trackDragPointer != nil || clipDrag != nil || installedEffectDrag != nil || catalogDrag != nil
            try? await Task.sleep(for: .milliseconds(status.playing || status.recording || dragging ? 33 : 75))
        }
    }

    private var catalogSidebar: some View {
        let destinations = Dictionary(uniqueKeysWithValues: CatalogKind.allCases.compactMap { kind in
            catalogDestination(kind).map { (kind, $0) }
        })
        return CatalogSidebar(library: catalogLibrary, assets: catalogAssets,
                               headerHeight: rulerHeight, footerHeight: masterHeight,
                               background: trackBackground, border: trackBorder, accent: accent,
                               enabled: canEditTracks && !arrangementDragging,
                               effectsOnly: workspace == .mixer,
                               instrument: workspace == .instrument,
                               available: catalogAvailability,
                               componentLayers: catalogComponentLayers, componentLayer: $catalogComponentLayer,
                               destination: { destinations[$0] }, add: addCatalogEntries,
                               audition: auditionCatalogChord, updateDrag: dragCatalogEntries,
                               finishDrag: finishCatalogDrop, cancelDrag: endCatalogDrag, kind: workspaceCatalog)
#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
        .environment(\.workflowCatalogFolder, workflowCatalogFolder)
#endif
    }

#if WORKFLOW_EVIDENCE
    private func workflowComponentCatalogDrop(_ track: UUID) async throws {
        guard let capture = displaySnapshot.workflowComponentCapture,
              let firstLayer = previewTracks.first(where: { $0.id == track })?.instrument?.layers?.first else {
            throw AudioPreferences.Error(message: "Missing instrument drag fixture.")
        }
        selectTrack(.init(track: track))
        instrumentCatalog = .components
        savedLowerPane = LowerPane.none.rawValue
        defer { workflowCatalogFolder = nil }
        catalogBinding(.components).wrappedValue = true
        // Track selection resets the Instrument page. Wait for the mounted tabs before selecting Layer 1.
        let tabDeadline = ContinuousClock.now + .seconds(8)
        while (instrumentEffectTabs.frames[firstLayer.id] == nil || !canEditTracks),
              ContinuousClock.now < tabDeadline {
            try await Task.sleep(for: .milliseconds(25))
        }
        guard instrumentEffectTabs.frames[firstLayer.id] != nil, canEditTracks else {
            throw AudioPreferences.Error(message: "The component fixture did not reveal the editable Layer 1 tab. "
                + "Workspace: \(workspace). Tracks: \(selectedTracks). Layer tabs: \(instrumentEffectTabs.frames).")
        }
        let originalLayers = Set(catalogComponentLayers.map(\.id))
        let firstPage = InstrumentPage.layer(firstLayer.id)
        let laneDeadline = ContinuousClock.now + .seconds(8)
        var addTab = CGRect.null
        repeat {
            if instrumentPage != firstPage { instrumentPage = firstPage }
            addTab = instrumentEffectTabs.addLayerTab.intersection(instrumentPanelFrame)
            if !addTab.isEmpty, instrumentEffectTabs.componentLanes[firstLayer.id] != nil, canEditTracks { break }
            try await Task.sleep(for: .milliseconds(25))
        } while ContinuousClock.now < laneDeadline
        guard !addTab.isEmpty, instrumentPage == firstPage, canEditTracks,
              instrumentEffectTabs.componentLanes[firstLayer.id] != nil else {
            throw AudioPreferences.Error(message: "Layer 1 and Add Layer are not ready. "
                + "Page: \(instrumentPage). Panel: \(instrumentPanelFrame). Add Layer: \(instrumentEffectTabs.addLayerTab). "
                + "Layer lanes: \(instrumentEffectTabs.componentLanes). Editable: \(canEditTracks).")
        }
        try await capture.requireKey()
        try await capture.save("instrument-layer-add-before")
        try capture.click(CGPoint(x: addTab.midX, y: addTab.midY))
        for _ in 0..<60 {
            if let id = instrumentPage.layer, !originalLayers.contains(id),
               instrumentEffectTabs.componentLanes[id] != nil, canEditTracks { break }
            try await Task.sleep(for: .milliseconds(50))
        }
        let added = catalogComponentLayers.filter { !originalLayers.contains($0.id) }
        guard added.count == 1, let secondLayer = added.first, instrumentPage == .layer(secondLayer.id),
              instrumentEffectTabs.componentLanes[secondLayer.id] != nil else {
            throw AudioPreferences.Error(message: "The Add Layer button must open the newly added layer.")
        }
        try await capture.save("instrument-layer-add-after")

        func drag(_ entry: String, to frame: () -> CGRect?, expectedOwner: UUID?, inLane: Bool,
                  image: String? = nil) async throws {
            workflowCatalogFolder = catalogLibrary.components.first { $0.entries.contains { $0.id == entry } }?.name
            var retriedFocusLoss = false
            for _ in 0..<60 {
                try await Task.sleep(for: .milliseconds(50))
                if !capture.window.isKeyWindow {
                    try await capture.requireKey()
                    continue
                }
                guard canEditTracks, let frame = frame()?.intersection(instrumentPanelFrame),
                      !frame.isEmpty, let content = capture.window.contentView,
                      let monitor = CatalogDragInput.Monitor.workflowSource(in: content, entry: entry),
                      let row = monitor.rows[entry] else { continue }
                let start = CGPoint(x: row.midX, y: row.midY)
                let end = CGPoint(x: frame.midX - monitor.origin.x, y: frame.midY - monitor.origin.y)
                try monitor.workflowEvent(.leftMouseDown, at: start)
                try monitor.workflowEvent(.leftMouseDragged, at: end)
                // AppKit cancels the gesture when the window loses focus. Retry only before release.
                if !capture.window.isKeyWindow, catalogDrag == nil, pendingTimingEdit == nil, !retriedFocusLoss {
                    retriedFocusLoss = true
                    continue
                }
                guard catalogDrag?.entries == [entry], catalogUnitTarget?.owner == expectedOwner,
                      catalogUnitTarget?.componentLane == (expectedOwner == nil ? nil : inLane),
                      pendingTimingEdit == nil else {
                    throw AudioPreferences.Error(message: "Unexpected \(entry) drop preview at \(frame) on \(instrumentPage). "
                        + "Drag entries: \(catalogDrag?.entries ?? []). Key window: \(capture.window.isKeyWindow). "
                        + "Expected owner: \(String(describing: expectedOwner)), lane: \(inLane). "
                        + "Actual owner: \(String(describing: catalogUnitTarget?.owner)), "
                        + "lane: \(String(describing: catalogUnitTarget?.componentLane)).")
                }
                if let image { try await capture.save(image) }
                let ghost = catalogComponentGhost
                guard ghost?.owner == (inLane ? expectedOwner : nil),
                      ghost?.entries.map(\.id) == (inLane ? [entry] : nil) else {
                    throw AudioPreferences.Error(message: "Unexpected \(entry) unit ghost at \(frame).")
                }
                try monitor.workflowEvent(.leftMouseUp, at: end)
                return
            }
            throw AudioPreferences.Error(message: "Component drag source or destination was not visible for \(entry) "
                + "(page \(instrumentPage), frame \(String(describing: frame())), catalog \(catalogVisible), editable \(canEditTracks)).")
        }

        for (layer, intoLane) in [(firstLayer, false), (firstLayer, true), (secondLayer, true)] {
            let before = try await playback.loadDocument().tracks.first { $0.id == track }?
                .instrument?.layers?.first { $0.id == layer.id }?.oscillators?.count ?? 0
            instrumentPage = intoLane ? .layer(layer.id) : .all
            try await drag("daw.oscillator", to: {
                intoLane ? instrumentEffectTabs.componentLanes[layer.id]
                    : instrumentEffectTabs.frames[layer.id]?.intersection(instrumentEffectTabs.viewport)
            }, expectedOwner: layer.id, inLane: intoLane,
               image: intoLane && layer.id == firstLayer.id ? "instrument-layer-component-ghost" : nil)
            for _ in 0..<60 {
                try await Task.sleep(for: .milliseconds(50))
                let count = try await playback.loadDocument().tracks.first { $0.id == track }?
                    .instrument?.layers?.first { $0.id == layer.id }?.oscillators?.count
                if count == before + 1, canEditTracks { break }
            }
            let count = try await playback.loadDocument().tracks.first { $0.id == track }?
                .instrument?.layers?.first { $0.id == layer.id }?.oscillators?.count
            guard count == before + 1 else {
                throw AudioPreferences.Error(message: "Component drop did not add exactly one oscillator to its layer.")
            }
        }
        try await drag("daw.lfo", to: { instrumentEffectTabs.componentLanes[secondLayer.id] },
                       expectedOwner: nil, inLane: false)
        guard catalogDrag == nil, catalogUnitTarget == nil, pendingTimingEdit == nil else {
            throw AudioPreferences.Error(message: "An incompatible component drop must cancel cleanly.")
        }

        for (page, entry, field) in [
            (InstrumentPage.lfos, "daw.lfo", "lfos"),
            (.envelopes, "daw.envelope", "envelopes"),
        ] {
            let instrument = try await playback.loadDocument().tracks.first { $0.id == track }?.instrument
            guard let instrument, let owner = page.owner(in: instrument) else {
                throw AudioPreferences.Error(message: "Missing \(field) drag destination.")
            }
            func count(_ instrument: SoundDeskProject.Instrument?) -> Int {
                let bus = page == .lfos ? instrument?.lfoLane : instrument?.envelopeLane
                return bus?.state[field]?.array?.filter { $0.object?["present"]?.flag != false }.count ?? 0
            }
            let before = count(instrument)
            instrumentPage = page
            try await drag(entry, to: { instrumentEffectTabs.componentLanes[owner] }, expectedOwner: owner, inLane: true,
                           image: "instrument-\(field)-component-ghost")
            var placed = false
            for _ in 0..<60 {
                try await Task.sleep(for: .milliseconds(50))
                let updated = try await playback.loadDocument().tracks.first { $0.id == track }?.instrument
                if count(updated) == before + 1, canEditTracks {
                    placed = true
                    break
                }
            }
            guard placed, catalogComponentGhost == nil else {
                throw AudioPreferences.Error(message: "The \(field) drop did not replace its ghost with one installed unit.")
            }
        }
        instrumentPage = .layer(secondLayer.id)
    }
#endif

    private var catalogComponentLayers: [SoundDeskProject.Instrument.Layer] {
        selectedInstrument?.layers ?? []
    }

    private var selectedInstrument: SoundDeskProject.Instrument? {
        guard let row = catalogSelectedRow?.id, let track = previewTracks.first(where: { $0.id == row.track }) else {
            return nil
        }
        if let subtrack = row.subtrack {
            return track.beat?.subtracks.first(where: { $0.id == subtrack })?.instrument
        }
        return track.kind == "midi" ? track.instrument : nil
    }

    private func updateInstrumentPlots(_ instrument: SoundDeskProject.Instrument, track: UUID) {
        let providerState: [String: EffectValue]?
        var positions: [UUID: SoundDeskPlayback.InstrumentPlotPosition] = [:]
        switch instrumentPage {
        case .layer(let id):
            if let layer = instrument.layers?.first(where: { $0.id == id }) {
                let amplitude = layer.state["amplitude"]?.object
                if amplitude?["contour"]?.object != nil, amplitude?["collapsed"]?.flag != true {
                    positions[id] = playback.instrumentPlot(id, track: track, kind: .amplitudeEnvelope)
                }
                if let sampler = layer.state["sampler"]?.object, sampler["collapsed"]?.flag != true,
                   let sampleID = sampler["id"]?.choice.flatMap(UUID.init(uuidString:)),
                   let sample = playback.instrumentPlot(id, track: track, kind: .sample) {
                    positions[sampleID] = sample
                }
                providerState = layer.state
            } else {
                providerState = nil
            }
        case .envelopes: providerState = instrument.envelopeLane?.state
        default: providerState = nil
        }
        for entry in providerState?["envelopes"]?.array ?? [] {
            if let fields = entry.object, fields["present"]?.flag == true, fields["collapsed"]?.flag != true,
               let id = fields["id"]?.choice.flatMap(UUID.init(uuidString:)) {
                positions[id] = playback.instrumentPlot(id, track: track, kind: .envelope)
            }
        }
        if positions != playbackReadings.instrumentPlots { playbackReadings.instrumentPlots = positions }
    }

    private var meteredInstrument: UUID? {
        guard workspace == .instrument, let row = catalogSelectedRow?.id, selectedInstrument != nil else { return nil }
        return row.subtrack ?? row.track
    }

    private var catalogAvailability: (CatalogKind, String) -> Bool {
        guard workspace == .instrument else { return { _, _ in true } }
        let page = instrumentPage
        let hasInstrument = selectedInstrument != nil
        let midi = catalogSelectedRow?.id.subtrack == nil
        return { kind, entry in
            guard kind == .components else { return true }
            return hasInstrument && (entry.hasPrefix("hosted:") ? page.layer != nil : page.accepts(entry, midi: midi))
        }
    }

    private func catalogEntryAvailable(_ kind: CatalogKind, _ entry: String) -> Bool {
        catalogAvailability(kind, entry)
    }

    private var catalogSelectedRow: SoundDeskProject.Row? {
        guard selectedTracks.count == 1 else { return nil }
        return project.visibleRows(collapsed: [], in: previewTracks).first { selectedTracks.contains($0.id) }
    }

    private var selectedChannelEffectsTarget: CatalogUnitTarget? {
        if let row = catalogSelectedRow { return .init(row: row.id) }
        return mixerMasterSelected ? .init(row: nil) : nil
    }

    private var selectedCatalogEffectsTarget: CatalogUnitTarget? {
        guard var target = selectedChannelEffectsTarget else { return nil }
        if target.row != nil, workspace == .instrument && !instrumentTrackEffectsTarget {
            target.owner = instrumentPage.layer
        }
        return target
    }

    private func catalogDestination(_ kind: CatalogKind) -> String? {
        if workspace == .mixer && kind != .effects { return nil }
        let row = catalogSelectedRow
        switch kind {
        case .effects:
            if workspace == .instrument && !instrumentTrackEffectsTarget,
               let id = instrumentPage.layer, let layer = selectedInstrument?.layers?.first(where: { $0.id == id }) {
                return layer.name
            }
            return row?.name ?? (mixerMasterSelected ? "Master" : nil)
        case .components: return row.flatMap { acceptsComponents($0) ? $0.name : nil }
        case .chords: return workspace == .timeline ? row.flatMap { $0.icon == "pianokeys" && $0.id.subtrack == nil ? $0.name : nil } : nil
        case .sources: return nil
        }
    }

    private func acceptsComponents(_ row: SoundDeskProject.Row) -> Bool {
        row.id.subtrack != nil || previewTracks.contains { $0.id == row.id.track && $0.kind == "midi" }
    }

    private func addCatalogEntries(_ kind: CatalogKind, _ entries: [String]) {
        guard canEditTracks, !arrangementDragging, !entries.isEmpty, catalogDestination(kind) != nil else { return }
        let entries = entries.filter { catalogEntryAvailable(kind, $0) }
        guard !entries.isEmpty else { return }
        let row = catalogSelectedRow?.id
        switch kind {
        case .chords:
            guard let row else { return }
            submitClipPlacement(.init(tracks: [], clips: [], catalog: .init(
                kind: kind, entries: entries, track: row.track, newTrack: nil, frame: playhead
            )))
        case .effects:
            guard let target = selectedCatalogEffectsTarget else { return }
            addCatalogUnits(kind, entries: entries, row: target.row, owner: target.owner)
        case .components:
            let owner = workspace == .instrument ? selectedInstrument.flatMap(instrumentPage.owner(in:)) : nil
            addCatalogUnits(kind, entries: entries, row: row, owner: owner)
        case .sources: break
        }
    }

    private func addCatalogUnits(_ kind: CatalogKind, entries: [String], row: SoundDeskProject.Row.ID?,
                                 insertion: EffectInsertPosition? = nil, owner: UUID? = nil,
                                 exactComponentOwner: Bool? = nil) {
        let layer = owner ?? (kind == .components && row == catalogSelectedRow?.id ? catalogComponentLayer : nil)
        let request = CatalogUnitEdit(kind: kind, entries: entries, track: row?.subtrack ?? row?.track,
                                              owner: layer, before: insertion?.before, exactComponentOwner: exactComponentOwner)
        let change = SoundDeskPlayback.TimingChange.catalogUnits(request)
        requestTimingEdit(change)
        if let insertion, pendingTimingEdit?.change == change || queuedTiming == change {
            pendingEffectInsertion = PendingEffectInsertion(request: request, target: .init(row: row, insertion: insertion, owner: owner))
        }
    }

    private var lowerPane: LowerPane {
#if WORKFLOW_EVIDENCE
        if workflowScenario?.timelineSelectionEffects == true { return .effects }
        if let workflowScenario, workflowScenario.showMixerEffectRows {
            return workflowScenario.showMixerEffectsLane ? .effects : .none
        }
        if let unitCase = workflowScenario?.unitCase { return unitCase.page == .effects ? .effects : .none }
        switch workflowScenario?.editing {
        case .inputMonitors, .midiMonitor: return .none
        default: break
        }
#endif
        let pane = LowerPane(rawValue: savedLowerPane) ?? (legacyEditorVisible ? .editor : .none)
        return workspace != .timeline && pane == .editor ? .none : pane
    }

    private var effectsMenu: EffectsMenuContext? {
        guard canEditTracks, canTogglePanels else { return nil }
        let target = selectedCatalogEffectsTarget
        let collapse: ((Bool) -> Void)? = target.flatMap { target in
            guard !effectIDs(in: target, tracks: previewTracks, project: currentProject).isEmpty else { return nil }
            return { collapsed in
                guard canEditTracks, canTogglePanels, selectedCatalogEffectsTarget == target else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [], track: target.track,
                                                      owner: target.owner, collapseEffects: collapsed)))
            }
        }
        return .init(catalog: target == nil ? [] : catalogLibrary.effects,
                     add: { addCatalogEntries(.effects, [$0]) },
                     setCollapsed: collapse, lane: target?.owner == nil ? lowerPaneBinding(.effects) : nil)
    }

    private func effectsLane(layer: SoundDeskProject.Instrument.Layer? = nil) -> some View {
        let row = catalogSelectedRow
        let lane = selectedChannelEffectsTarget.map { CatalogUnitTarget(row: $0.row, owner: layer?.id) }
        let track = lane?.track
        let owner = row.flatMap { row in previewTracks.first { $0.id == row.id.track } }
        let effects: [SoundDeskProject.Effect]
        if let layer {
            effects = layer.effects ?? []
        } else if let subtrack = row?.id.subtrack {
            effects = owner?.beat?.subtracks.first { $0.id == subtrack }?.effects ?? []
        } else if let owner {
            effects = owner.effects ?? []
        } else {
            effects = mixerMasterSelected ? currentProject.master.effects ?? [] : []
        }
        let destination = layer?.name ?? row?.name ?? (mixerMasterSelected ? "Master" : nil)
        let pendingRequests = [pendingTimingEdit?.change, queuedTiming].compactMap { change -> CatalogUnitEdit? in
            guard let lane, case .catalogUnits(let request)? = change, request.track == lane.track,
                  request.owner == lane.owner else { return nil }
            return request
        }
        let pendingEffectEdits = pendingRequests.compactMap(\.effect)
        let localMovePending = pendingRequests.contains { request in
            if request.effect?.operation == .move { return true }
            guard let transfer = request.transfer else { return false }
            return !transfer.duplicate && transfer.track == track && transfer.owner == layer?.id
        }
        let pendingBandMoves = Set(pendingEffectEdits.compactMap { effect -> UUID? in
            guard effect.operation == .moveBand else { return nil }
            return effect.id
        })
        let pendingModulationMoves = Set(pendingEffectEdits.compactMap { effect -> UUID? in
            guard effect.modulation?.operation == .move || effect.modulation?.operation == .copy else { return nil }
            return effect.id
        })
        func matches(_ target: CatalogUnitTarget?) -> Bool {
            guard let lane, let target else { return false }
            return target.row == lane.row && target.owner == lane.owner
        }
        let installedInsertion = matches(installedEffectTarget) ? installedEffectTarget?.insertion : nil
        let pendingTransfer = matches(pendingEffectTransfer?.target) ? pendingEffectTransfer : nil
        let dragInsertion = matches(catalogUnitTarget) ? catalogUnitTarget?.insertion : nil
        let pending = matches(pendingEffectInsertion?.target) ? pendingEffectInsertion : nil
        let insertion = installedInsertion ?? pendingTransfer?.target.insertion ?? dragInsertion ?? pending?.target.insertion
        let incomingIDs = dragInsertion != nil ? catalogDrag?.entries : pending?.request.entries
        let catalogIncoming = (incomingIDs ?? []).compactMap { id in
            catalogLibrary.effects.lazy.flatMap(\.entries).first { $0.id == id }?.effectPreview
        }
        let incoming: [SoundDeskProject.Effect]
        if installedInsertion != nil, let drag = installedEffectDrag { incoming = drag.effects }
        else if let pendingTransfer { incoming = pendingTransfer.effects }
        else { incoming = catalogIncoming }
        return EffectsLane(name: destination, title: layer == nil ? "Effects Lane" : "Layer Effects",
            effects: effects, sampleRate: currentProject.sampleRateHz, catalog: catalogLibrary.effects,
            background: laneBackground, headerBackground: trackBackground, border: trackBorder, accent: accent,
            editable: canEditTimelineControls && !arrangementDragging && lane != nil,
            editPending: !canEditTracks,
            playing: playing,
            effectMovePending: localMovePending,
            pendingBandMoves: pendingBandMoves,
            pendingModulationMoves: pendingModulationMoves,
            dropArea: layer == nil ? effectsDropArea : instrumentEffectsDropArea, owner: row?.id,
            input: destination == nil || effects.isEmpty ? nil : .init(track: track, layer: layer?.id),
            insertion: insertion, incoming: incoming,
            catalogDragActive: installedInsertion != nil || dragInsertion != nil,
            updateDrop: {
                if let catalogDrag { updateCatalogPreview(catalogDrag) }
                refreshInstalledEffectDrop()
            },
            transferDrag: lane.map { lane in
                .init(route: { routeInstalledEffect($0, from: lane, effects: effects) },
                      cancel: { endInstalledEffectDrag(from: lane) })
            },
            dragActive: lane != nil && installedEffectDrag?.source == lane,
            liftedEffects: liftedInstalledEffects,
            revealEffects: lane != nil && revealTransferredEffects?.target == lane ? revealTransferredEffects?.ids : nil,
            didRevealEffects: { revealTransferredEffects = nil },
            response: { await playback.effectResponse($0, band: $1, preview: $2) },
            previewEffect: { effect in
                guard effect == nil || (lane != nil && canEditTracks) else { return }
                playback.previewEffect(effect.map { .init(kind: .effects, entries: [], track: track, owner: layer?.id, effect: $0) })
            },
            knobSession: effectKnobSession,
            commitEffectPreview: { effect in
                guard lane != nil, canEditTracks else { return false }
                let change = SoundDeskPlayback.TimingChange.catalogUnits(.init(kind: .effects, entries: [], track: track, owner: layer?.id, effect: effect))
                requestTimingEdit(change)
                return pendingTimingEdit?.change == change || queuedTiming == change
            },
            plots: { await playback.effectPlots($0) },
            loudnessAction: { id, reset in
                guard lane != nil, canEditTracks else { return }
                playback.loudnessAction(id, reset: reset)
            },
            toggleBandSolo: { effect, band in
                guard lane != nil, canEditTracks else { return }
                playback.toggleEffectBandSolo(effect, band: band)
            },
            resetEffectOutput: { playback.resetEffectOutput($0) },
            modulation: { await playback.effectModulation($0, on: track) },
            modulationRevision: modulationRevision, sidechainPlayback: playback,
            railColor: levelRailColor,
            focusOnOpen: layer == nil && workspace == .timeline,
            close: layer == nil ? { savedLowerPane = LowerPane.none.rawValue } : nil,
            add: { entry, before in
                guard lane != nil, canEditTracks else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [entry], track: track, owner: layer?.id, before: before)))
            },
            edit: { edit in
                guard lane != nil, canEditTracks else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [], track: track, owner: layer?.id, effect: edit)))
            }, reorder: { ids, before in
                guard lane != nil, canEditTracks else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [], track: track, owner: layer?.id, before: before,
                                                     transfer: .init(track: track, owner: layer?.id, ids: ids, duplicate: false))))
            }, remove: { ids in
                guard lane != nil, canEditTracks else { return }
                requestTimingEdit(.catalogUnits(.init(kind: .effects, entries: [], track: track, owner: layer?.id,
                                                     removeEffects: ids)))
            })
            .id(layer?.id ?? track)
    }

    private func auditionCatalogChord(_ entry: String?) {
        let row = catalogSelectedRow
        let track = row?.icon == "pianokeys" && row?.id.subtrack == nil ? row?.id.track : nil
        playback.auditionChord(entry, on: track)
    }

    private func dragCatalogEntries(_ kind: CatalogKind, _ entries: [String], _ point: CGPoint) {
        guard !catalogCancelled, canEditTracks, !arrangementDragging, !entries.isEmpty,
              workspace == .timeline || kind == .effects || (workspace == .instrument && kind == .components) else { return }
        let local = CGPoint(x: point.x - timelineFrame.minX, y: point.y - timelineFrame.minY)
        let drag = catalogDrag ?? CatalogDrag(kind: kind, entries: entries, point: local)
        drag.point = local
        if catalogDrag == nil { catalogDrag = drag }
        updateCatalogPreview(drag)
    }

    private func finishCatalogDrop(_ point: CGPoint) {
        defer { endCatalogDrag() }
        guard let drag = catalogDrag else { return }
        dragCatalogEntries(drag.kind, drag.entries, point)
        guard canEditTracks, !arrangementDragging else { return }
        if let request = clipRequest, clipPreview != nil {
            submitClipPlacement(request)
        } else if let destination = catalogUnitTarget {
            addCatalogUnits(drag.kind, entries: drag.entries, row: destination.row,
                            insertion: destination.insertion, owner: destination.owner,
                            exactComponentOwner: workspace == .instrument && drag.kind == .components ? true : nil)
        }
    }

    private func updateCatalogPreview(_ drag: CatalogDrag) {
        if workspace == .instrument {
            let point = CGPoint(x: drag.point.x + timelineFrame.minX, y: drag.point.y + timelineFrame.minY)
            let target: CatalogUnitTarget?
            if drag.kind == .effects {
                target = catalogEffectInsertion(at: point)
            } else if drag.kind == .components {
                target = catalogComponentTarget(at: point, entries: drag.entries)
            } else {
                target = nil
            }
            if catalogUnitTarget != target { catalogUnitTarget = target }
            catalogUnitSnap.update(target)
            (target == nil ? SoundDeskCursor.operationNotAllowed : .dragCopy).set()
            return
        }
        if workspace == .mixer {
            let point = CGPoint(x: drag.point.x + timelineFrame.minX, y: drag.point.y + timelineFrame.minY)
            let target = catalogEffectInsertion(at: point) ?? mixerDropArea.target(at: point).map { target in
                switch target {
                case .track(let row): CatalogUnitTarget(row: row)
                case .master: CatalogUnitTarget(row: nil)
                }
            }
            if catalogUnitTarget != target { catalogUnitTarget = target }
            catalogUnitSnap.update(target)
            (target == nil ? SoundDeskCursor.operationNotAllowed : .dragCopy).set()
            return
        }
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        let index = timelineDropRowIndex(at: drag.point)
        let row = index.flatMap { rows.indices.contains($0) ? rows[$0] : nil }
        if drag.kind.placesClips {
            let placement = index.flatMap { _ in catalogClipPlacement(drag, row: row) }
            let request = placement?.request
            if clipRequest != request {
                clipRequest = request
                let preview = request.flatMap(playback.preview)
                clipPreview = preview?.tracks
                previewPatterns = patterns(for: preview?.assets ?? [])
                catalogIncoming = Set(preview?.incoming ?? [])
            }
            let timeSnap = clipTimeSnapFeedback.reached(clipPreview != nil ? placement?.snap : nil)
            let laneSnap = clipLaneSnapFeedback.reached(clipPreview != nil ? request?.catalog?.track ?? request?.catalog?.newTrack : nil)
            if timeSnap || laneSnap { TimelineSnapFeedback<Double>.pulse() }
        } else {
            let globalPoint = CGPoint(x: drag.point.x + timelineFrame.minX, y: drag.point.y + timelineFrame.minY)
            let target: CatalogUnitTarget?
            if drag.kind == .effects, let insertion = catalogEffectInsertion(at: globalPoint) {
                target = insertion
            } else if drag.kind == .effects, let row = returnRow(at: drag.point) {
                target = CatalogUnitTarget(row: row.id)
            } else if let row, drag.kind == .effects || acceptsComponents(row) {
                target = CatalogUnitTarget(row: row.id)
            } else if drag.kind == .effects, timelineMasterVisible, drag.point.x >= 0, drag.point.x < headerWidth,
                      (workspaceHeight - masterHeight...workspaceHeight).contains(drag.point.y) {
                target = CatalogUnitTarget(row: nil)
            } else {
                target = nil
            }
            if catalogUnitTarget != target { catalogUnitTarget = target }
            catalogUnitSnap.update(target)
        }
        (clipPreview != nil || catalogUnitTarget != nil ? SoundDeskCursor.dragCopy : SoundDeskCursor.operationNotAllowed).set()
    }

    private func catalogComponentTarget(at point: CGPoint, entries: [String]) -> CatalogUnitTarget? {
        guard let instrument = selectedInstrument, let row = catalogSelectedRow?.id,
              instrumentPanelFrame.contains(point) else { return nil }
        guard let page = instrumentEffectTabs.componentPage(at: point, in: instrument, showing: instrumentPage),
              let owner = page.owner(in: instrument),
              playback.canDropComponents(.init(kind: .components, entries: entries,
                                               track: row.subtrack ?? row.track, owner: owner)) else { return nil }
        return .init(row: row, owner: owner, componentLane: instrumentEffectTabs.componentLanes[owner]?.contains(point) == true)
    }

    private var catalogComponentGhost: InstrumentCatalogGhost? {
        guard let drag = catalogDrag, drag.kind == .components,
              let target = catalogUnitTarget, target.componentLane, let owner = target.owner else { return nil }
        let catalog = catalogLibrary.components.flatMap(\.entries)
        let entries = drag.entries.compactMap { id in catalog.first { $0.id == id && $0.componentPreview != nil } }
        guard !entries.isEmpty else { return nil }
        let origin = timelineFrame.origin
        return InstrumentCatalogGhost(owner: owner, entries: entries) {
            CGPoint(x: drag.point.x + origin.x, y: drag.point.y + origin.y)
        }
    }

#if os(iOS)
    private func showsCatalogLabel(_ drag: CatalogDrag) -> Bool {
        switch drag.kind {
        case .chords: clipPreview == nil || clipRequest?.catalog?.kind != .chords
        case .effects: catalogUnitTarget?.insertion == nil
        case .components: catalogComponentGhost == nil
        case .sources: true
        }
    }
#endif

    private func catalogEffectInsertion(at point: CGPoint, heldGrip: CGFloat? = nil) -> CatalogUnitTarget? {
        let owner = catalogSelectedRow?.id
        let layer = workspace == .instrument && owner != nil ? instrumentPage.layer : nil
        let layerVisible = layer != nil && instrumentPanelFrame.contains(point)
            && point.y >= instrumentPanelFrame.minY + TimelineRulerMetrics.height
        let layerInsertion = instrumentEffectsDropArea.updatePointer(layerVisible ? point : nil, heldGrip: heldGrip)
        let overLane = lowerPane == .effects && selectedChannelEffectsTarget != nil && effectsDropArea.owner == owner
        let trackInsertion = effectsDropArea.updatePointer(overLane ? point : nil, heldGrip: heldGrip)
            .map { CatalogUnitTarget(row: owner, insertion: $0) }
        return layerInsertion.map { CatalogUnitTarget(row: owner, insertion: $0, owner: layer) } ?? trackInsertion
    }

    private func routeInstalledEffect(_ pointer: EffectStripDragRedirect.Pointer,
                                      from source: CatalogUnitTarget, effects: [SoundDeskProject.Effect]) -> Bool {
        if cancelledInstalledEffect == pointer.id {
            if pointer.released { cancelledInstalledEffect = nil }
            return true
        }
        guard canEditTracks, !arrangementDragging, catalogDrag == nil else {
            endInstalledEffectDrag(from: source)
            return true
        }
        if installedEffectDrag?.source != source { endInstalledEffectDrag() }
        if installedEffectDrag == nil {
            let ids = Set(pointer.ids)
            let group = effects.filter { ids.contains($0.id) }
            guard group.count == ids.count, !group.isEmpty else { return true }
            installedEffectDrag = InstalledEffectDrag(source: source, effects: group, pointer: pointer)
        }
        guard let drag = installedEffectDrag else { return true }
        drag.pointer = pointer
        let area = source.owner == nil ? effectsDropArea : instrumentEffectsDropArea
        let visibleSource = source.owner == nil || (instrumentPanelFrame.contains(pointer.position)
            && pointer.position.y >= instrumentPanelFrame.minY + rulerHeight)
        if !pointer.copying, visibleSource, area.frame.contains(pointer.position) {
            if pointer.released {
                endInstalledEffectDrag(from: source)
            } else if drag.redirecting {
                drag.redirecting = false
                clearInstalledEffectPreview()
            }
            return false
        }
        drag.redirecting = true
        if pointer.copying {
            if !liftedInstalledEffects.isEmpty { liftedInstalledEffects.removeAll() }
        } else if liftedInstalledEffects.isEmpty {
            liftedInstalledEffects = Set(pointer.ids)
        }
        refreshInstalledEffectDrop()
        if pointer.released {
            let target = installedEffectTarget
            let request = drag.checkedRequest
            endInstalledEffectDrag(from: source)
            if let target, let request {
                let ids = effectIDs(in: target, tracks: previewTracks, project: currentProject)
                requestTimingEdit(.catalogUnits(request))
                if pendingTimingEdit?.change == .catalogUnits(request) {
                    pendingEffectTransfer = .init(target: target, effects: drag.effects, originalIDs: Set(ids), copying: pointer.copying)
                }
            }
        }
        return true
    }

    private func refreshInstalledEffectDrop() {
        guard let drag = installedEffectDrag, drag.redirecting else { return }
        let pointer = drag.pointer
        let target = catalogEffectInsertion(at: pointer.position, heldGrip: pointer.gripX)
            ?? installedEffectAppendTarget(at: pointer.position)
        let request = target.flatMap { target -> CatalogUnitEdit? in
            if !pointer.copying, target.row == drag.source.row, target.owner == drag.source.owner,
               effectIDs(in: target, tracks: previewTracks, project: currentProject)
                   .suffix(pointer.ids.count).elementsEqual(pointer.ids) { return nil }
            return .init(kind: .effects, entries: [], track: target.track, owner: target.owner,
                         before: target.insertion?.before,
                         transfer: .init(track: drag.source.track, owner: drag.source.owner, ids: pointer.ids,
                                         duplicate: pointer.copying))
        }
        if drag.checkedRequest != request {
            drag.checkedRequest = request
            drag.compatible = request.map(playback.canTransferEffect) ?? false
        }
        let validTarget = drag.compatible ? target : nil
        if installedEffectTarget != validTarget {
            installedEffectTarget = validTarget
            installedEffectSnap.update(validTarget)
        }
        (validTarget == nil ? SoundDeskCursor.operationNotAllowed : pointer.copying ? .dragCopy : .closedHand).set()
    }

    private func installedEffectAppendTarget(at point: CGPoint) -> CatalogUnitTarget? {
        guard timelineFrame.contains(point) else { return nil }
        if workspace == .mixer {
            switch mixerDropArea.target(at: point) {
            case .track(let row): return .init(row: row)
            case .master: return .init(row: nil)
            case nil: return nil
            }
        }
        if workspace == .instrument,
           let row = catalogSelectedRow?.id,
           let layer = instrumentEffectTabs.layer(at: point, among: selectedInstrument?.layers?.map(\.id) ?? []) {
            return .init(row: row, owner: layer)
        }
        let local = CGPoint(x: point.x - timelineFrame.minX, y: point.y - timelineFrame.minY)
        if workspace == .instrument && local.x >= headerWidth { return nil }
        if masterHeight > 0, local.x < headerWidth, local.y >= timelineFrame.height - masterHeight {
            return .init(row: nil)
        }
        if let row = returnRow(at: local) { return .init(row: row.id) }
        guard let index = timelineDropRowIndex(at: local) else { return nil }
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        guard rows.indices.contains(index) else { return nil }
        return .init(row: rows[index].id)
    }

    private func effectIDs(in target: CatalogUnitTarget, tracks: [SoundDeskProject.Track], project: SoundDeskProject) -> [UUID] {
        guard let row = target.row else { return project.master.effects?.map(\.id) ?? [] }
        let track = tracks.first { $0.id == row.track }
        let subtrack = track?.beat?.subtracks.first { $0.id == row.subtrack }
        if let owner = target.owner {
            let instrument = row.subtrack == nil ? track?.instrument : subtrack?.instrument
            return instrument?.layers?.first { $0.id == owner }?.effects?.map(\.id) ?? []
        }
        return (row.subtrack == nil ? track?.effects : subtrack?.effects)?.map(\.id) ?? []
    }

    private func endInstalledEffectDrag(from source: CatalogUnitTarget? = nil) {
        guard let drag = installedEffectDrag, source == nil || source == drag.source else { return }
        installedEffectDrag = nil
        clearInstalledEffectPreview()
    }

    private func clearInstalledEffectPreview() {
        installedEffectTarget = nil
        liftedInstalledEffects.removeAll()
        installedEffectSnap.reset()
        _ = effectsDropArea.updatePointer(nil)
        _ = instrumentEffectsDropArea.updatePointer(nil)
        if appearsActive { SoundDeskCursor.arrow.set() }
    }

    private func catalogClipPlacement(_ drag: CatalogDrag, row: SoundDeskProject.Row?)
        -> (request: TimelineClipPlacement, snap: Double?)? {
        guard row?.id.subtrack == nil else { return nil }
        let overHeader = drag.point.x < headerWidth + gutter
        guard row != nil || !overHeader else { return nil }
        let clock = currentProject.clock
        let coordinate = (drag.point.x - headerWidth - gutter + horizontalOffset) / timelineScale
        let raw = overHeader ? 0 : frame(at: max(0, coordinate))
        var snapped: UInt64?
        if !overHeader, !shiftHeld {
            let radius = 6 * Double(currentProject.sampleRateHz) / timelineScale
            if let target = clock.gridTarget(near: Double(raw), within: 0...Double(max(lastSeekFrame, raw)), scale: timelineScale) {
                snapped = clock.boundedFrame(target.frame, within: 0...UInt64.max, scale: timelineScale, snap: false)
            } else if let nearest = row?.clips.flatMap({ [$0.startFrame, $0.endFrame] }).min(by: {
                abs(Double($0) - Double(raw)) < abs(Double($1) - Double(raw))
            }), abs(Double(nearest) - Double(raw)) <= radius { snapped = nearest }
        }
        let request = TimelineClipPlacement(tracks: [], clips: [], catalog: .init(kind: drag.kind, entries: drag.entries,
                                            track: row?.id.track, newTrack: row == nil ? drag.newTrack : nil, frame: snapped ?? raw))
        return (request, snapped.map(Double.init))
    }

    @discardableResult
    private func submitClipPlacement(_ request: TimelineClipPlacement,
                                     optionPreview: [SoundDeskProject.Track]? = nil) -> Bool {
        guard pendingClipPlacement == nil else { return false }
        guard playback.place(request) else {
            submitAudio(false)
            return false
        }
        let displayed = optionPreview ?? (clipRequest == request ? clipPreview : nil)
        pendingClipPlacement = .init(request: request, tracks: displayed,
                                     patterns: optionPreview == nil && displayed != nil ? previewPatterns : [:])
        return true
    }

    @discardableResult
    private func releaseClipPlacement() -> Bool {
        defer { clearClipPreview() }
        guard let request = clipRequest, clipPreview?.isEmpty == false else { return false }
        return submitClipPlacement(request)
    }

#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
    func workflowClipRelease(_ stage: TimelineClipReleaseStage) {
        switch stage {
        case .preview(let placement):
            savedLowerPane = LowerPane.none.rawValue
            timelineInspector = nil
            horizontalOffset = 0
            scrollPosition.scrollTo(x: 0)
            verticalScrollPosition.scrollTo(edge: .top)
            clipRequest = placement
            let reply = playback.preview(placement)
            clipPreview = reply?.tracks
            previewPatterns = patterns(for: reply?.assets ?? [])
            precondition(clipPreview?.isEmpty == false, "The move must have a valid preview.")
        case .release:
            guard let move = clipRequest?.clips.first,
                  let track = previewTracks.first(where: { $0.id == move.track }),
                  let original = track.clips.first(where: { $0.id == move.id }) else {
                preconditionFailure("The fixture must move an existing clip within its track.")
            }
            holdClipPlacementReply = true
            precondition(releaseClipPlacement(), "The move must be accepted.")
            let displayed = displayedArrangementTrack(track.id)?.clips
            precondition(displayed?.first(where: { $0.id == original.id })?.startFrame == move.frame,
                         "The released clip must stay at its destination while the reply is held.")
            precondition(clipPreview == nil && original.startFrame != move.frame,
                         "The fixture must exercise the pending placement after clearing its drag preview.")
        case .finish:
            holdClipPlacementReply = false
        }
    }
#endif

#if targetEnvironment(simulator)
    private func workflowCaptureClipRelease(_ capture: (String) async throws -> Void) async throws {
        switchWorkspace(.timeline)
        scrollPosition.scrollTo(x: 0)
        verticalScrollPosition.scrollTo(y: 0)
        try await capture("timeline-clip-move-before")
        guard let track = previewTracks.first(where: { $0.kind == "audio" && !$0.clips.isEmpty }),
              let clip = track.clips.first,
              let row = timelineRows(in: previewTracks, collapsed: collapsedTracks)
                .firstIndex(where: { $0.id == .init(track: track.id) }),
              let input = TouchWorkflow.touchSurface(.timeline), let window = input.window else {
            throw CocoaError(.fileReadCorruptFile)
        }
        let scale = timelineScale
        let x = currentProject.seconds(clip.startFrame) * scale
        let inset = min(16, currentProject.seconds(clip.lengthFrames) * scale / 2)
        let start = CGPoint(x: headerWidth + gutter + x + inset - horizontalOffset,
                            y: laneTop + (CGFloat(row) + 0.5) * rowHeight - verticalOffset)
        let end = CGPoint(x: min(input.bounds.maxX - 6, start.x + 80), y: start.y)
        let translation = CGPoint(x: end.x - start.x, y: 0)
        let viewport = CGPoint(x: horizontalOffset, y: verticalOffset)
        guard translation.x > 4, input.acceptsTouch(at: input.convert(start, to: window)) else {
            throw AudioPreferences.Error(message: "The Timeline did not accept a touch on the clip body.")
        }
        input.trackPan(at: start, translation: .zero, phase: .began)
        input.trackPan(at: end, translation: translation, phase: .changed)
        guard let destination = clipRequest?.clips.first(where: { $0.id == clip.id })?.frame,
              destination > clip.startFrame, timelineTouchPanOrigin == nil else {
            input.trackPan(at: end, translation: translation, phase: .cancelled)
            throw AudioPreferences.Error(message: "Dragging the clip body must preview a clip move without panning.")
        }
        try await capture("timeline-clip-move-preview")
        holdClipPlacementReply = true
        defer { workflowClipRelease(.finish) }
        input.trackPan(at: end, translation: translation, phase: .ended)
        guard CGPoint(x: horizontalOffset, y: verticalOffset) == viewport,
              displayedArrangementTrack(track.id)?.clips.first(where: { $0.id == clip.id })?.startFrame == destination else {
            throw AudioPreferences.Error(message: "The clip must stay at its preview destination when the touch ends.")
        }
        try await capture("timeline-clip-move-pending")
        workflowClipRelease(.finish)
        for _ in 0..<100 where pendingClipEdit != nil {
            try await Task.sleep(for: .milliseconds(50))
        }
        guard previewTracks.first(where: { $0.id == track.id })?.clips
            .first(where: { $0.id == clip.id })?.startFrame == destination else {
            throw CocoaError(.fileReadCorruptFile)
        }
        try await capture("timeline-clip-move-committed")
    }

    private func workflowCatalogDrop(_ kind: CatalogKind, capture: (String) async throws -> Void) async throws {
        for _ in 0..<100 where pendingClipEdit != nil || pendingTimingEdit != nil {
            try await Task.sleep(for: .milliseconds(50))
        }
        guard pendingClipEdit == nil, pendingTimingEdit == nil else {
            throw AudioPreferences.Error(message: "The preceding catalog edit did not finish.")
        }
        let folders = catalogLibrary.folders(in: kind, assets: catalogAssets)
        let folder = kind == .sources ? folders.first { $0.name == "Audio" } : folders.first
        let trackKind = kind == .chords || kind == .components ? "midi" : "audio"
        guard let folder, let entry = folder.entries.first,
              let track = previewTracks.first(where: { $0.kind == trackKind }) else {
            throw AudioPreferences.Error(message: "Missing \(kind.title) drag fixture.")
        }
        let layer = track.instrument?.layers?.first
        if kind == .components {
            guard layer != nil, entry.id == "daw.oscillator" else {
                throw AudioPreferences.Error(message: "Missing oscillator drag fixture.")
            }
            switchWorkspace(.instrument)
            instrumentCatalog = kind
            selectTrack(.init(track: track.id))
        } else {
            switchWorkspace(.timeline)
            timelineCatalog = kind
            selectTrack(.init(track: track.id))
        }
        timelineInspector = .none
        workflowCatalogFolder = folder.name
        defer { workflowCatalogFolder = nil }
        verticalScrollPosition.scrollTo(y: 0)
        savedLowerPane = (kind == .effects ? LowerPane.effects : .none).rawValue

        var surface: CatalogDragInput.Surface?
        var point = CGPoint.zero
        for _ in 0..<100 {
            try await Task.sleep(for: .milliseconds(50))
            guard canEditTracks, let input = CatalogDragInput.Surface.forWorkflow(kind) else { continue }
            switch kind {
            case .effects:
                guard !effectsDropArea.frame.isEmpty, effectsDropArea.owner?.track == track.id else { continue }
                point = CGPoint(x: effectsDropArea.frame.midX, y: effectsDropArea.frame.midY)
            case .components:
                guard let layer else { continue }
                guard selectedTracks == [.init(track: track.id)] else {
                    selectTrack(.init(track: track.id))
                    continue
                }
                guard instrumentPage == .layer(layer.id) else {
                    instrumentPage = .layer(layer.id)
                    continue
                }
                guard let frame = instrumentEffectTabs.componentLanes[layer.id] else { continue }
                let visible = frame.intersection(instrumentPanelFrame)
                guard !visible.isEmpty else { continue }
                point = CGPoint(x: visible.midX, y: visible.midY)
            case .chords, .sources:
                let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
                guard let index = rows.firstIndex(where: { $0.id.track == track.id && $0.id.subtrack == nil }) else { continue }
                point = CGPoint(x: timelineFrame.minX + headerWidth + gutter + viewportWidth / 2,
                                y: timelineFrame.minY + laneTop + (CGFloat(index) + 0.5) * rowHeight - verticalOffset)
            }
            if input.startWorkflowDrag(entry: entry.id) {
                surface = input
                break
            }
        }
        guard let surface, let drag = catalogDrag, drag.entries == [entry.id], showsCatalogLabel(drag) else {
            throw AudioPreferences.Error(message: "The \(kind.title) row did not start a catalog drag.")
        }
        if kind == .components { try await capture("catalog-components-lift") }
        surface.moveWorkflowDrag(to: point)
        let previewed = switch kind {
        case .effects: catalogUnitTarget?.row?.track == track.id && catalogUnitTarget?.insertion != nil
        case .components: catalogComponentGhost?.owner == layer?.id && catalogComponentGhost != nil
        case .chords, .sources: clipRequest?.catalog?.track == track.id && clipPreview != nil
        }
        guard previewed, showsCatalogLabel(drag) == (kind == .sources) else {
            throw AudioPreferences.Error(message: "The \(kind.title) drop did not preview on its destination.")
        }
        try await capture("catalog-\(kind.rawValue)-drag")
        surface.finishWorkflowDrag(at: nil)
        guard catalogDrag == nil, catalogUnitTarget == nil, clipPreview == nil,
              pendingClipEdit == nil, pendingTimingEdit == nil,
              surface.startWorkflowDrag(entry: entry.id) else {
            throw AudioPreferences.Error(message: "The \(kind.title) drag did not cancel cleanly.")
        }
        surface.moveWorkflowDrag(to: point)
        surface.finishWorkflowDrag(at: point)
        for _ in 0..<100 {
            try await Task.sleep(for: .milliseconds(50))
            guard let updated = try await playback.loadDocument().tracks.first(where: { $0.id == track.id }) else { break }
            switch kind {
            case .effects:
                let previous = Set(track.effects?.map(\.id) ?? [])
                let added = updated.effects?.filter { !previous.contains($0.id) } ?? []
                if added.count == 1 && added[0].unit.typeId == entry.id { return }
            case .components:
                let placed = updated.instrument?.layers?.first { $0.id == layer?.id }
                if placed?.oscillators?.count == (layer?.oscillators?.count ?? 0) + 1 { return }
            case .chords, .sources:
                let previous = Set(track.clips.map(\.id))
                let added = updated.clips.filter { !previous.contains($0.id) }
                if let clip = added.first, added.count == 1,
                   kind == .chords || clip.assetId.uuidString == entry.id { return }
            }
        }
        throw AudioPreferences.Error(message: "The \(kind.title) drop did not commit exactly one item.")
    }
#endif

    private func cancelCatalogDrag() {
        if catalogDrag != nil {
            endCatalogDrag()
            catalogCancelled = true
        }
    }

    private func endCatalogDrag() {
        catalogCancelled = false
        if catalogDrag != nil {
            clearClipPreview()
            if appearsActive { SoundDeskCursor.arrow.set() }
        }
        catalogDrag = nil
        catalogUnitTarget = nil
        _ = effectsDropArea.updatePointer(nil)
        _ = instrumentEffectsDropArea.updatePointer(nil)
        catalogUnitSnap.reset()
        catalogIncoming.removeAll()
    }

    private func submitAudio(_ accepted: Bool) {
        if !accepted && !audioUnavailable {
            playbackError = "The audio engine could not accept the command. Try again."
        }
    }

#if WORKFLOW_EVIDENCE
    private func workflowTimelineDropSpace(clip: SoundDeskProject.Clip, trackID: UUID) async throws {
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        let occupiedHeight = CGFloat(rows.count) * rowHeight
        guard let source = rows.first(where: { $0.id == .init(track: trackID) }) else {
            throw AudioPreferences.Error(message: "The Timeline drop-space source track is missing.")
        }
        let deadline = ContinuousClock.now + .seconds(5)
        var end: CGPoint?
        repeat {
            let lastBottom = laneTop + occupiedHeight - verticalOffset
            let point = CGPoint(x: headerWidth + gutter + 20, y: lastBottom + rowHeight / 2)
            if occupiedHeight > scrollingTrackBottom - laneTop,
               scrollingTrackBottom - lastBottom >= rowHeight - 2,
               timelineDropRowIndex(at: point) == rows.count {
                end = point
                break
            }
            verticalScrollPosition.scrollTo(edge: .bottom)
            try await Task.sleep(for: .milliseconds(25))
        } while ContinuousClock.now < deadline
        guard let end else {
            throw AudioPreferences.Error(message: "The overflowing Timeline did not expose a full drop row above Master.")
        }
        let originalIDs = previewTracks.map(\.id)
        beginClipDrag(track: source, clip: clip, mode: .move, origin: end)
        updateClipPreview(free: true, copy: false)
        guard let target = clipRequest?.tracks.first, clipRequest?.tracks.count == 1,
              clipPreview?.first(where: { $0.id == target.id })?.clips.contains(where: { $0.id == clip.id }) == true else {
            preconditionFailure("Dropping in the reserved row must preview the clip on a new track.")
        }
        precondition(previewTracks.map(\.id) == originalIDs &&
                     previewTracks.first(where: { $0.id == trackID })?.clips.contains(where: { $0.id == clip.id }) == true,
                     "The preview must leave the saved tracks and source clip intact.")
    }
#endif

    private func followPlayhead(_ status: TimelineAudioStatus) {
        guard workspace == .timeline, status.playing else {
            if playbackReadings.timelineFollow.isTracking { playbackReadings.timelineFollow = .init() }
            return
        }
        let scale = timelineScale
        let x = currentProject.seconds(status.frame) * scale
        let canScroll = !panningTimeline && timelineTouchPanOrigin == nil && selectionDrag?.touchSelection != true
            && pendingZoomOffset == nil && !status.buffering
            && SoundDeskEvent.pressedMouseButtons == 0 && rulerPointer == nil
            && editorPlayheadDrag.preview == nil && clipDrag == nil
        if let offset = playbackReadings.timelineFollow.offset(
            frame: status.frame, x: x, offset: horizontalOffset, viewport: viewportWidth,
            contentWidth: scrollExtent * scale, playing: status.playing, canScroll: canScroll, looping: loopEnabled
        ) {
            scrollPosition.scrollTo(x: offset)
        }
    }

    private func bodyHeight(_ height: CGFloat, rowCount: Int) -> CGFloat {
        return max(1, height - rulerHeight - arrangementHeight - masterHeight - 2, CGFloat(rowCount) * rowHeight)
    }

    private func setHorizontalZoom(_ proposed: Double, anchor: Double, scale: Double, viewport: Double) {
        let current = fittingArrangement ? scale : zoom
        let next = min(max(3000, current), max(min(1, current), proposed))
        guard next != current else { return }
        playbackReadings.timelineFollow.suspend()
        pendingZoomOffset = WorkspaceZoom.offset(
            from: pendingZoomOffset ?? horizontalOffset, at: anchor, oldScale: current,
            newScale: next, duration: scrollExtent, viewport: viewport
        )
        zoom = next
        fittingArrangement = false
    }

    private var trackToolbar: some View {
        HStack(spacing: 8) {
            Menu {
                trackCreationContextMenu(parent: nil)
            } label: {
                Image(systemName: "plus")
                    .font(.system(size: 15, weight: .medium))
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .tint(.primary)
            .frame(width: 28, height: 24)
            .background(SoundDeskControlStyle.surface, in: .rect(cornerRadius: 6))
            .help("Add Track")
            .accessibilityLabel("Add Track")
            .disabled(trackEditBlocksControls || trackDragSelection != nil)

            Button(action: duplicateTrack) {
                Image(systemName: "plus.square.on.square")
                    .font(.system(size: 14, weight: .medium))
                    .frame(width: 28, height: 24)
            }
            .buttonStyle(SoundDeskControlStyle())
            .disabled(selectedTracks.isEmpty || trackEditBlocksControls || trackDragSelection != nil)
            .help("Duplicate Track")
            .accessibilityLabel("Duplicate Track")

            Spacer()
            if workspace == .timeline {
                let arrangementAction = arrangementExpanded ? "Collapse Arrangement Lanes" : "Expand Arrangement Lanes"
                Button {
                    arrangementVisibility.expanded.wrappedValue.toggle()
                } label: {
                    Image(systemName: arrangementExpanded
                          ? "menubar.arrow.up.rectangle" : "menubar.arrow.down.rectangle")
                        .font(.system(size: 14, weight: .medium))
                        .frame(width: 28, height: 24)
                }
                .buttonStyle(SoundDeskControlStyle())
                .contextMenu { TimelineArrangementVisibilityItems(visibility: arrangementVisibility) }
                .help(arrangementAction)
                .accessibilityLabel(arrangementAction)
            }
        }
        .padding(.horizontal, 8)
        .frame(width: headerWidth)
    }

    private var selectedTrackIndex: Int? {
        guard selectedTracks.count == 1, let selectedTrack = selectedTracks.first else { return nil }
        return previewTracks.firstIndex { $0.id == selectedTrack.track }
    }

    private var midiTargets: [UUID] {
        let midi = previewTracks.filter { $0.kind == "midi" }
        let armed = midi.map(\.id).filter { armedTracks.contains(.init(track: $0)) }
        if !armed.isEmpty { return armed }
        if let selected = recordingSelection, midi.contains(where: { $0.id == selected }) {
            return [selected]
        }
        return []
    }

    private var recordingBusy: Bool { recording || recordRequested || requestingMicrophone }

    private var recordingSelection: UUID? {
        if let recordingTrack, selectedTracks.contains(recordingTrack) {
            return recordingTrack.subtrack == nil ? recordingTrack.track : nil
        }
        return previewTracks.first { selectedTracks.contains(.init(track: $0.id)) }?.id
    }

    private var recordingArms: Set<UUID> { Set(armedTracks.map(\.track)) }

    private var audioRecordingTargets: Set<UUID> {
        let ids = Set(previewTracks.filter { $0.kind == nil || $0.kind == "audio" }.map(\.id))
        let arms = recordingArms
        if !arms.isEmpty { return ids.intersection(arms) }
        if let selected = recordingSelection, ids.contains(selected) { return [selected] }
        return []
    }

    private var audioMonitorRoutes: [AudioRecording.Route] {
        previewTracks.compactMap { track in
            guard track.kind == nil || track.kind == "audio",
                  inputMonitors.contains(track.id)
            else { return nil }
            let route = inputRoutes[track.id]
            let channels = route?.device == inputDevice ? route?.channels : nil
            return .init(track: track.id, channels: channels ?? .init())
        }
    }

    private var usesInputMonitoringFixture: Bool {
#if WORKFLOW_EVIDENCE
        true
#elseif os(iOS) && targetEnvironment(simulator)
        CommandLine.arguments.contains("--workflow-demo") || CommandLine.arguments.contains("--workflow-open-recent")
#else
        false
#endif
    }

    private func updateInputMonitoring() {
        guard !usesInputMonitoringFixture else { return }
        let routes = audioMonitorRoutes
        if routes.isEmpty {
            playback.setInputMonitoring([])
            return
        }
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized:
            playback.setInputMonitoring(routes)
        case .notDetermined:
            guard !monitorPermissionPending && !requestingMicrophone else { return }
            monitorPermissionPending = true
            Task {
                let allowed = await AVCaptureDevice.requestAccess(for: .audio)
                monitorPermissionPending = false
                if allowed { playback.setInputMonitoring(audioMonitorRoutes) }
            }
        default:
            playback.setInputMonitoring([])
        }
    }

    private var canStartRecording: Bool {
        guard recordingReady, !recordingBusy, !loopEnabled, canEditTracks,
              !monitorPermissionPending, !midiTargets.isEmpty || !audioRecordingTargets.isEmpty,
              documentActivity == nil, catalogDrag == nil, installedEffectDrag == nil, !arrangementDragging
        else { return false }
        let needsMIDI = audioRecordingTargets.isEmpty || midiTargets.contains(where: recordingArms.contains)
        return !needsMIDI || midiConnected
    }

    private func record() {
        let route = AudioRecording.Request(
            selected: recordingSelection, armed: recordingArms,
            inputRoutes: inputRoutes.compactMap { id, route in
                route.device == inputDevice ? .init(track: id, channels: route.channels) : nil
            },
            countInBars: countInEnabled ? countInBars.rawValue : 0
        )
        if recording {
            submitAudio(playback.record(route))
            return
        }
        let audio = audioRecordingTargets
        if !audio.isEmpty && AVCaptureDevice.authorizationStatus(for: .audio) != .authorized {
            requestingMicrophone = true
            Task {
                let allowed = await AVCaptureDevice.requestAccess(for: .audio)
                requestingMicrophone = false
                if allowed {
                    startRecording(route, audio: audio)
                } else {
                    playbackError = "Allow SoundDesk (Native Preview) to use the microphone in System Settings."
                }
            }
        } else {
            startRecording(route, audio: audio)
        }
    }

    private func startRecording(_ request: AudioRecording.Request, audio: Set<UUID>) {
        guard playback.record(request) else { submitAudio(false); return }
        frozenAudioTracks = audio
        recordRequested = true
    }

    private func inputPicker(_ row: SoundDeskProject.Row, label: String, compact: Bool = false) -> some View {
        let selection = Binding<AudioRecording.Channels>(
            get: {
                if let route = inputRoutes[row.id.track], route.device == inputDevice { return route.channels }
                return .init()
            },
            set: { inputRoutes[row.id.track] = (inputDevice, $0) }
        )
        let options = AudioRecording.Channels.available(recordingInputChannels)
        return Group {
            if compact {
                UnitPicker(title: label, selection: selection, options: options,
                           drawsSurface: false, fillsWidth: true) { $0.label }
            } else {
                Picker(label, selection: selection) {
                    ForEach(options, id: \.self) { Text($0.label).tag($0) }
                }
            }
        }
        .disabled(recordingBusy)
        .tint(.primary)
    }

    private func midiInputChoices(_ track: SoundDeskProject.Track) -> some View {
        Group {
            if let options = catalogLibrary.midiOptions(for: track.midiOptions) {
                MIDIInputChoices(options: options, edit: { editMIDIInput(track.id, $0) })
                    .disabled(!canEditTracks)
            }
        }
    }

    private func editMIDIInput(_ track: UUID, _ input: SoundDeskProject.Track.MIDIInput) {
        guard canEditTracks else { return }
        requestTrackEdit(.init(operation: .midiInput, trackId: track, midiInput: input))
    }

    private func setMIDIMonitor(_ track: UUID, mode: SoundDeskProject.Track.MIDIInput.Monitor) {
        guard let source = previewTracks.first(where: { $0.id == track && $0.kind == "midi" }),
              var options = catalogLibrary.midiOptions(for: source.midiOptions),
              options.monitor != mode else { return }
        options.monitor = mode
        editMIDIInput(track, options)
    }

    private var canEditTracks: Bool {
        appearsActive && canEditTimeline
    }

    private var isEffectEditPending: Bool {
        if case .catalogUnits(let request)? = pendingTimingEdit?.change {
            return request.kind == .effects || request.instrument != nil
        }
        return false
    }

    private var trackEditBlocksControls: Bool {
        switch pendingTrackMove?.operation {
        case .send, .group, .ungroup, .collapse, .move, .reorderSubtracks, .reorderReturns, nil: false
        default: true
        }
    }

    private var canEditTimeline: Bool {
        timelineEditingAvailable()
    }

    private func timelineEditingAvailable(ignoringRulerDrag: Bool = false) -> Bool {
        timelineControlsAvailable(ignoringRulerDrag: ignoringRulerDrag) && pendingTrackMove == nil && pendingTimingEdit == nil
    }

    // Focus and short edit requests gate input separately from the controls' appearance.
    private var canEditTimelineControls: Bool {
        timelineControlsAvailable()
    }

    private var marqueeInputAvailable: Bool {
        timelineControlsAvailable(ignoringSelectionDrag: true) && pendingTrackMove == nil && pendingTimingEdit == nil
            && !arrangementDragging && catalogDrag == nil
    }

    private func timelineControlsAvailable(showingPendingBeatSteps: Bool = false, ignoringRulerDrag: Bool = false,
                                           ignoringSelectionDrag: Bool = false) -> Bool {
        !recordingBusy && !documentExclusive && !memoryDetailsVisible && audioReady && playbackError == nil && trackRename == nil
            && (ignoringRulerDrag || rulerPointer == nil)
            && !trackEditBlocksControls && (pendingTimingEdit == nil || isEffectEditPending)
            && (pendingClipEdit == nil || showingPendingBeatSteps) && preparingFinderDrop == nil
            && trackDragSelection == nil && clipDrag == nil && (ignoringSelectionDrag || selectionDrag == nil)
            && !historyPending && !tempoHistoryOpen
    }

    private var canEditLowerEditor: Bool {
        canEditLowerEditorControls && pendingTrackMove == nil && pendingTimingEdit == nil
    }

    private var canEditLowerEditorControls: Bool {
        lowerEditorControlsAvailable()
    }

    private func lowerEditorControlsAvailable(showingPendingBeatSteps: Bool = false) -> Bool {
        timelineControlsAvailable(showingPendingBeatSteps: showingPendingBeatSteps)
            && !arrangementDragging && catalogDrag == nil && normalizationRequest == nil
    }

    private var acceptsEditShortcut: Bool {
        guard catalogDrag == nil, !arrangementDragging, !SoundDeskInput.editingText,
              SoundDeskEvent.pressedMouseButtons == 0 else { return false }
        let event = SoundDeskInput.event
        return event?.type != .keyDown || event?.isARepeat == false
    }

    private var activeMarquee: TimelineMarqueeDrag? {
        guard case .marquee(let drag) = selectionDrag?.mode else { return nil }
        return drag
    }

    // Commands and panels see the live result. Only release commits it to the workspace.
    private var currentSelection: TimelineClipMarquee.Selection {
        activeMarquee?.selection ?? restingSelection
    }

    private var selectedClips: Set<UUID> {
        get { currentSelection.ids }
        nonmutating set {
            restingSelection.ids = newValue
            if activeMarquee == nil { clipHighlights.display(newValue) }
        }
    }

    private var primaryClipID: UUID? {
        get { if let drag = activeMarquee { drag.primary } else { restingSelection.primary } }
        nonmutating set { restingSelection.primary = newValue }
    }

    private func clipSelected(_ id: UUID) -> Bool {
        clipHighlights[id]
    }

    private var primaryClip: SoundDeskProject.Clip? {
        if let drag = activeMarquee, let primary = drag.primary,
           let clip = previewTracks.lazy.flatMap(\.clips).first(where: { $0.id == primary }) {
            return clip
        }
        let selection = currentSelection
        guard !selection.ids.isEmpty else { return nil }
        let clips = previewTracks.lazy.flatMap(\.clips).filter { selection.ids.contains($0.id) }
        return clips.first { $0.id == selection.primary } ?? clips.first
    }

    private func editClipOptions(_ edit: TimelineClipPlacement.EditorEdit) {
        guard canEditLowerEditor else { return }
        let request = TimelineClipPlacement(tracks: [], clips: [], editor: edit)
        // Options have no pointer preview. Validate once before queuing the edit so
        // the form and waveform can show the same values through publication.
        guard let tracks = playback.preview(request)?.tracks else {
            playbackError = "Could not apply the clip settings to this selection."
            return
        }
        submitClipPlacement(request, optionPreview: tracks)
    }

    private var pinnedEditorTrack: SoundDeskProject.Track? {
        guard let id = lowerEditorTrack, selectedTracks.allSatisfy({ $0.track == id }) else { return nil }
        return previewTracks.first { $0.id == id }
    }

    private var editorTrack: SoundDeskProject.Track? {
        pinnedEditorTrack ?? primaryClip.flatMap { clip in previewTracks.first { $0.clips.contains { $0.id == clip.id } } }
            ?? selectedTrackIndex.map { previewTracks[$0] }
    }

    private var selectedEditorClip: SoundDeskProject.Clip? {
        guard let pinned = pinnedEditorTrack else { return primaryClip }
        let primary = primaryClipID
        return pinned.clips.first { $0.id == primary }
            ?? pinned.clips.first { clipSelected($0.id) }
    }

    @ViewBuilder private var lowerEditorPane: some View {
        let original = editorTrack
        let selection = selectedEditorClip
        let pending = pendingClipPlacement
        let destination = selection.flatMap { clip in pending?.request.clips.first { $0.id == clip.id }?.track }
        let track = pending?.track(over: original, destination: destination) ?? original
        let selected = selection.flatMap { clip in track?.clips.first { $0.id == clip.id } }
        let marquee = activeMarquee
        EditorClipFocus(clips: track?.clips ?? [], selected: selected, playhead: { timelinePlayhead }) { clip in
            lowerEditor(track: track, focused: clip)
        }
        .onChange(of: marquee == nil ? nil : track?.id, initial: true) { _, _ in
            guard let marquee, let track else { return }
            marquee.lastAudioTrack = track.kind == nil || track.kind == "audio" ? track : nil
        }
    }

    private func lowerEditor(track: SoundDeskProject.Track?, focused: SoundDeskProject.Clip?) -> some View {
        let asset = focused.flatMap { clip in catalogAssets.last { $0.id == clip.assetId } }
        let pendingBeatSteps = pendingClipEdit?.editor.flatMap {
            $0.clip == focused?.id ? $0.beatStepChanges : nil
        }
        let waveformRow = track.flatMap { owner in
            project.visibleRows(collapsed: [], in: previewTracks).first { $0.id.track == owner.id }
        }
        let midiPatterns: [UUID: SoundDeskProject.Asset.MIDI]
        if let track, track.kind == "midi" {
            let patternIDs = Set(track.clips.map(\.assetId))
            midiPatterns = Dictionary(catalogAssets.compactMap { asset in
                patternIDs.contains(asset.id) ? asset.midiPattern.map { (asset.id, $0) } : nil
            }, uniquingKeysWith: { _, last in last })
        } else {
            midiPatterns = [:]
        }
        let clipControls = EditorClipControls(
            active: $lowerEditorGestureActive, cancellation: lowerEditorGestureCancellation,
            readSelection: { .init(ids: selectedClips, primary: primaryClip?.id) },
            isSelected: clipSelected,
            select: { selection in
                guard let track else { return }
                clipKeyboardScope = .editor
                keyboardFocus = .editor
                lowerEditorTrack = track.id
                selectedClips = selection.ids
                primaryClipID = selection.primary ?? track.clips.first { selection.ids.contains($0.id) }?.id
                selectTracksForClips(fallback: .init(track: track.id))
                arrangementSelection.removeAll()
                timeRange = nil
            },
            moveSources: { selection, primary in
                let sources = previewTracks.flatMap { track in
                    track.clips.filter { selection.contains($0.id) }.map {
                        TimelineClipPlacement.MoveSource(clip: $0, track: track.id, neighbors: track.clips)
                    }
                }
                guard let first = sources.first(where: { $0.clip.id == primary }) else { return [] }
                return [first] + sources.filter { $0.clip.id != primary }
            },
            preview: { request in
                if let request, canEditLowerEditor {
                    lowerEditorClipPreview = true
                    clipRequest = request
                    let reply = playback.preview(request)
                    clipPreview = reply?.tracks
                    let assets = reply?.assets ?? []
                    previewPatterns = patterns(for: assets)
                    guard let clips = clipPreview?.first(where: { $0.id == track?.id })?.clips else { return nil }
                    let midi = Dictionary(uniqueKeysWithValues: assets.compactMap { asset in
                        asset.midiPattern.map { (asset.id, $0) }
                    })
                    return .init(clips: clips, midiPatterns: midi)
                }
                if lowerEditorClipPreview {
                    lowerEditorClipPreview = false
                    clearClipPreview()
                }
                return nil
            },
            commit: { request in
                guard canEditLowerEditor else { return }
                if clipRequest != request {
                    let reply = playback.preview(request)
                    clipRequest = request
                    clipPreview = reply?.tracks
                    previewPatterns = patterns(for: reply?.assets ?? [])
                    defer { clearClipPreview() }
                    if clipPreview?.isEmpty == false { submitClipPlacement(request) }
                } else if clipPreview?.isEmpty == false {
                    submitClipPlacement(request)
                }
            },
            trimBounds: playback.midiTrimBounds,
            loopBounds: playback.clipLoopBounds,
            createPattern: { x, scale, free in
                guard let track else { return false }
                return createPattern(in: track.id, at: x, scale: scale, free: free, fromEditor: true)
            }
        )
        // The last audio view can stay mounted behind the empty prompt until
        // release. Only the actual owner supplies focus, commands and meters.
        return LowerEditorPane(
            track: track, retainedAudioTrack: activeMarquee?.lastAudioTrack, clip: focused, asset: asset,
            selectedAudio: { audioOptions(selectedOptionClips) },
            clipOptions: { clipInspector(editor: true, focus: focused) }, analysisSource: analysisSource,
            midiPatterns: midiPatterns, pianoViewport: pianoViewport, accent: accent, background: laneBackground,
            border: trackBorder, headerBackground: trackBackground, palette: palette, playhead: { playhead },
            playing: playing && !buffering && rulerPointer == nil,
            clock: displayClock, sampleRate: currentProject.sampleRateHz,
            editable: lowerEditorControlsAvailable(showingPendingBeatSteps: pendingBeatSteps != nil),
            showsClipOptions: visibleInspector != .clips,
            optionHeld: optionHeld, commandHeld: commandHeld,
            editMIDIInput: editMIDIInput, midiOptions: catalogLibrary.midiOptions(for: track?.midiOptions),
            scales: catalogLibrary.midiScales,
            projectID: currentProject.projectId, editTrack: { requestTrackEdit($0) },
            auditionEnabled: $editorAuditionEnabled,
            audition: { playback.auditionEditor($0) }, releaseAudition: { playback.releaseEditorAudition() },
            beatSample: loadBeatSample, beatSampleTarget: beatSampleTarget,
            beatRowFrame: { id, frame in beatEditorDropGeometry.rows[id] = frame },
            beatRows: beatEditorRows(track, gutterColor: color(waveformRow?.color)),
            select: { if let track { selectClip($0, on: .init(track: track.id), fromEditor: true) } },
            seek: { seek(to: $0) }, playheadDrag: $editorPlayheadDrag, close: { savedLowerPane = LowerPane.none.rawValue },
            edit: { edit in
                guard canEditLowerEditor else { return }
                submitClipPlacement(.init(tracks: [], clips: [], editor: edit))
            },
            editMIDI: { changes in
                guard canEditLowerEditor, !changes.isEmpty else { return }
                submitClipPlacement(.init(tracks: [], clips: [], midiEdits: changes))
            },
            createMIDIGap: { gap in
                guard canEditLowerEditor else { return false }
                return submitClipPlacement(.init(tracks: [], clips: [], midiGap: gap))
            },
            previewMIDIDraw: playback.previewMIDIDraw,
            pendingMIDINote: pendingClipEdit?.midiGap?.note.id ?? pendingClipEdit?.midiEdits?.first?.notes.first?.id,
            transportPlaying: playing, previewNotePitch: playback.previewNotePitch,
            moveMIDINotes: { changes, gesture in
                guard canEditLowerEditor, !changes.isEmpty else {
                    playback.previewNotePitch(nil)
                    return false
                }
                let request = TimelineClipPlacement(tracks: [], clips: [], midiEdits: changes, midiPitchGesture: gesture)
                let accepted = submitClipPlacement(request)
                if !accepted { playback.previewNotePitch(nil) }
                return accepted
            },
            audioViewport: audioViewport, beatViewport: beatViewport,
            clipControls: clipControls, clipEditMenu: clipEditorEditMenu(for: track?.id),
            beatClipLengthBounds: playback.beatClipLengthBounds,
            keyboardFocus: $keyboardFocus, midiNoteClipboardFocused: $midiNoteClipboardFocused,
            beatStrokeActive: $beatStrokeActive,
            beatStrokeCancellation: beatStrokeCancellation,
            pendingBeatSteps: pendingBeatSteps,
            loopRange: $loopRange, shiftHeld: $shiftHeld, loopEnabled: loopControl,
            loopTint: Self.timingGold, frameLimit: lastSeekFrame,
            audioCommand: { action, clip in
                if let track {
                    performClipCommand(action, target: .init(clip: clip, track: .init(track: track.id)), fromEditor: true)
                }
            },
            canAudioCommand: { action, clip in
                guard let track else { return false }
                return clipCommandAvailable(action, target: .init(clip: clip, track: .init(track: track.id)))
            },
            editorColumns: playback.editorColumns,
            fadeWaveforms: { clip, geometry, bounds, clips, context in
                if let waveformRow {
                    crossfadeArtwork(clip, geometry: geometry, bounds: bounds, clips: clips, track: waveformRow, context: context)
                }
            },
            analyzeAudio: { await playback.analyzeAudio($0) },
            reportError: { playbackError = $0 },
            clipColor: { clip in
                let index = track.flatMap { owner in previewTracks.firstIndex { $0.id == owner.id } } ?? 0
                return color(clip.color ?? track?.color ?? .trackColor(index))
            },
            addSubtrack: {
                if let track, track.kind == "beat", canEditLowerEditor {
                    requestTrackEdit(.init(operation: .addSubtrack, trackId: track.id), expand: track.id)
                }
            },
            mixSubtrack: { row, mute in
                guard canEditLowerEditor else { return }
                requestTrackEdit(.init(operation: .mix, targets: [row], mute: mute))
            }
        )
    }

    private func beatEditorRows(_ track: SoundDeskProject.Track?, gutterColor: Color) -> BeatEditorRows {
        let owner = track?.id
        return BeatEditorRows(
            selected: Set(selectedTracks.filter { $0.track == owner }.compactMap(\.subtrack)),
            renaming: trackRename.flatMap { edit in
                edit.row.track == owner && edit.location == .beatEditor ? edit : nil
            },
            canReorder: canEditLowerEditor && !lowerEditorGestureActive && !beatStrokeActive,
            editPending: pendingTrackMove?.operation == .reorderSubtracks,
            press: { point in
                beatEditorHeaderFocused = false
                guard let track, canEditLowerEditor, !lowerEditorGestureActive, !beatStrokeActive,
                      !beatEditorReordering,
                      let row = beatEditorDropGeometry.rows.first(where: { $0.value.contains(point) }),
                      point.x >= row.value.maxX - BeatEditorRows.mixInset else { return }
                selectBeatEditorSubtrack(row.key, on: track, extend: extendsSelection)
            },
            select: { id, extend in
                guard let track, canEditLowerEditor else { return }
                selectBeatEditorSubtrack(id, on: track, extend: extend)
                beatEditorHeaderFocused = true
            },
            beginReorder: { ids in
                guard let owner else { return }
                selectedTracks = Set(ids.map { .init(track: owner, subtrack: $0) })
                lowerEditorTrack = owner
                focusLowerEditor()
                beatEditorHeaderFocused = true
                beatEditorReordering = true
            },
            endReorder: { beatEditorReordering = false },
            reorder: { ids, target in
                guard let owner, canEditLowerEditor else { return false }
                reorderMixerSubtracks(owner, ids, target)
                return pendingTrackMove?.operation == .reorderSubtracks
            },
            gutterColor: gutterColor, rail: levelRailColor,
            mixValue: { row, kind, fallback in
                Binding(get: {
                    (kind == .pan ? trackPan[row] : trackGain[row]) ?? fallback
                }, set: { value in
                    if kind == .pan { trackPan[row] = value }
                    else { trackGain[row] = value }
                })
            },
            liveMix: beatEditorMixEdit,
            commitMix: { row, kind, value in
                guard canEditLowerEditor, !beatEditorReordering else { return }
                submitAudio(playback.mix(row, kind == .pan ? TimelineAudioPan : TimelineAudioGain, value))
            },
            levels: { playbackReadings.tracks[$0] ?? .init() },
            resetPeaks: { submitAudio(playback.resetMeter(for: $0)) },
            rename: { id in
                guard let track, canEditLowerEditor else { return }
                renameBeatEditorSubtrack(id, on: track)
            },
            finishRename: { id, name in finishTrackRename(name, expected: id) },
            duplicate: { id in
                guard let owner, canEditLowerEditor else { return }
                requestTrackEdit(.init(operation: .duplicateSubtracks, selection: [id], trackId: owner))
            },
            delete: { id in
                guard let owner, canEditLowerEditor else { return }
                let row = SoundDeskProject.Row.ID(track: owner, subtrack: id)
                let siblings = selectedTracks.filter { $0.track == owner && $0.subtrack != nil }
                lowerEditorTrack = owner
                deleteTracks(siblings.contains(row) ? siblings : [row])
            }
        )
    }

    private func beatEditorMixEdit(_ row: SoundDeskProject.Row.ID, output: UUID,
                                   kind: TrackKnob.Kind) -> EffectKnobEdit<Double> {
        func request(_ value: Double) -> CatalogUnitEdit {
            .init(kind: .components, entries: [], track: row.subtrack,
                  instrument: .init(operation: .parameter, owner: output,
                                    path: [kind == .pan ? "pan" : "gain_db"], value: .number(value)))
        }
        return .init(session: effectKnobSession, pending: pendingTimingEdit != nil, preview: { value in
            guard value == nil || canEditLowerEditor && !beatEditorReordering else { return }
            playback.previewEffect(value.map(request))
        }, commit: { value in
            guard canEditLowerEditor, !beatEditorReordering else { return false }
            let change = SoundDeskPlayback.TimingChange.catalogUnits(request(value))
            requestTimingEdit(change)
            guard pendingTimingEdit?.change == change else { return false }
            if kind == .pan { trackPan[row] = nil }
            else { trackGain[row] = nil }
            return true
        })
    }

    private func selectBeatEditorSubtrack(_ id: UUID, on track: SoundDeskProject.Track, extend: Bool) {
        guard track.beat?.subtracks.contains(where: { $0.id == id }) == true else { return }
        let row = SoundDeskProject.Row.ID(track: track.id, subtrack: id)
        let matchingScope = selectedTracks.allSatisfy { $0.track == track.id && $0.subtrack != nil }
        if extend && matchingScope { toggleSelection(row, in: &selectedTracks) }
        else { selectedTracks = [row] }
        lowerEditorTrack = track.id
        focusLowerEditor()
    }

    private func renameBeatEditorSubtrack(_ id: UUID, on track: SoundDeskProject.Track) {
        guard let row = track.beat?.subtracks.first(where: { $0.id == id }) else { return }
        selectBeatEditorSubtrack(id, on: track, extend: false)
        startTrackRename(.init(track: track.id, subtrack: id), name: row.name, in: .beatEditor)
    }

    private func showLowerEditor(for clip: SoundDeskProject.Clip, track: SoundDeskProject.Row.ID, fit: Bool = false) {
        editorFitRequest = fit ? clip.id : nil
        finishTrackRename()
        lowerEditorTrack = nil
        arrangementSelection.removeAll()
        timeRange = nil
        selectedTracks = [track]
        selectedClips = [clip.id]
        primaryClipID = clip.id
        if lowerPane == .editor { focusLowerEditor() }
        savedLowerPane = LowerPane.editor.rawValue
    }

    private func clipMenuLabel(_ action: TimelineClipCommand, target: ClipMenuTarget? = nil) -> String {
        if action == .mute, (target?.clip ?? primaryClip)?.muted == true { return "Enable" }
        if action == .addPattern, let index = selectedTrackIndex, previewTracks[index].kind == "beat" {
            return "Add beat pattern"
        }
        return action.label
    }

    private func createPattern(in id: UUID, at x: CGFloat, scale: Double, free: Bool, fromEditor: Bool) -> Bool {
        guard appearsActive, workspace == .timeline, canEditLowerEditor, !lowerEditorGestureActive,
              !beatStrokeActive, !beatEditorReordering, finderHover == nil, !SoundDeskInput.modal,
              !SoundDeskInput.sheet, !SoundDeskInput.editingText,
              let track = previewTracks.first(where: { $0.id == id }),
              track.kind == "midi" || (!fromEditor && track.kind == "beat")
        else { return false }
        let geometry = TimelineClipSnapGeometry(clock: currentProject.clock, scale: scale, sampleRate: currentProject.sampleRateHz)
        guard let start = geometry.patternStart(at: x, clips: track.clips, snapClips: previewTracks.flatMap(\.clips), free: free)
        else { return false }
        let command = TimelineClipCommandRequest(action: .addPattern, clips: [], primary: nil, track: id, frame: start.frame)
        guard submitClipPlacement(.init(tracks: [], clips: [], command: command)) else { return false }
        if start.target != nil { TimelineSnapFeedback<Double>.pulse() }
        if fromEditor {
            focusLowerEditor()
        } else {
            lowerEditorTrack = nil
            clipKeyboardScope = .timeline
            keyboardFocus = .timeline
        }
        arrangementSelection.removeAll()
        timeRange = nil
        return true
    }

    private func clipMenuRequest(_ action: TimelineClipCommand, target: ClipMenuTarget?,
                                 frame: UInt64) -> TimelineClipCommandRequest {
        let selection: Set<UUID>
        if let target, !selectedClips.contains(target.clip.id) { selection = [target.clip.id] }
        else { selection = selectedClips }
        let ids = previewTracks.lazy.flatMap(\.clips).map(\.id).filter(selection.contains)
        let row = target?.track ?? (selectedTracks.count == 1 ? selectedTracks.first : nil)
        let track = action == .importAudio ? row?.track ?? previewTracks.first?.id : row?.track
        return .init(action: action, clips: Array(ids), primary: target?.clip.id ?? primaryClip?.id,
                     track: track, frame: frame, midiNoteSplit: action == .split ? midiNoteSplit : nil)
    }

    private func canPerformClipCommand(_ action: TimelineClipCommand, target: ClipMenuTarget? = nil,
                                       fromEditor: Bool = false) -> Bool {
        (fromEditor ? canEditLowerEditor : canEditTracks) && clipCommandAvailable(action, target: target)
    }

    private func clipCommandAvailable(_ action: TimelineClipCommand, target: ClipMenuTarget?) -> Bool {
        guard !arrangementDragging, target != nil || arrangementSelection.isEmpty, catalogDrag == nil,
              normalizationRequest == nil else { return false }
        if target == nil, timeRange != nil, action != .importAudio, action != .addPattern { return action == .delete }
        if action == .edit { return target != nil || primaryClip != nil }
        if action == .separate {
            guard separationAvailable,
                  clipMenuRequest(action, target: target, frame: 0).clips.count == 1,
                  let clip = target?.clip ?? primaryClip else { return false }
            return catalogAssets.contains { $0.id == clip.assetId && $0.catalogType == "Audio" }
        }
        if action == .addPattern, selectedTracks.first?.subtrack != nil { return false }
        // Menu validation may run while SwiftUI rebuilds accessibility. Only Split uses the frame.
        let frame = action == .split ? (playing ? playback.status.frame : playhead) : 0
        return playback.canPerform(clipMenuRequest(action, target: target, frame: frame))
    }

    private func performClipCommand(_ action: TimelineClipCommand, target: ClipMenuTarget? = nil,
                                    fromEditor: Bool = false) {
        guard fromEditor || acceptsEditShortcut, canPerformClipCommand(action, target: target, fromEditor: fromEditor)
        else { return }
        if action == .delete, target == nil, deleteTimeRange() { return }
        let request = clipMenuRequest(action, target: target, frame: playhead)
        switch action {
        case .edit:
            if let target { showLowerEditor(for: target.clip, track: target.track) }
            else if let clip = primaryClip,
                    let track = previewTracks.first(where: { $0.clips.contains { $0.id == clip.id } }) {
                showLowerEditor(for: clip, track: .init(track: track.id))
            }
        case .importAudio:
#if os(macOS)
            guard let window = NSApp.keyWindow else { return }
            let panel = NSOpenPanel()
            panel.title = "Import clip"
            panel.allowedContentTypes = [.audio, .mpeg4Movie]
            panel.beginSheetModal(for: window) { result in
                guard result == .OK, let url = panel.url else { return }
                var edit = request
                edit.path = url.path
                let placement = TimelineClipPlacement(tracks: [], clips: [], command: edit)
                if playback.importAudio(url, using: placement) { pendingClipPlacement = .init(request: placement) }
                else { submitAudio(false) }
            }
#else
            Task {
                guard let url = await TouchFiles.choose([.audio, .mpeg4Movie]) else { return }
                var edit = request
                edit.path = url.path
                let placement = TimelineClipPlacement(tracks: [], clips: [], command: edit)
                if playback.importAudio(url, using: placement) { pendingClipPlacement = .init(request: placement) }
                else { submitAudio(false) }
            }
#endif
        case .separate:
            if let clip = request.clips.first { separateClip(clip) }
        case .normalize:
            normalizationRequest = request
        default:
            submitClipPlacement(.init(tracks: [], clips: [], command: request))
        }
    }

    private func clipContextMenu(_ clip: SoundDeskProject.Clip, on track: SoundDeskProject.Row.ID) -> some View {
        let target = ClipMenuTarget(clip: clip, track: track)
        let isAudio = catalogAssets.contains { $0.id == clip.assetId && $0.catalogType == "Audio" }
        return TimelineClipMenuItems(context: true, showReverse: isAudio,
                                     label: { clipMenuLabel($0, target: target) },
                                     enabled: { canPerformClipCommand($0, target: target) },
                                     perform: { performClipCommand($0, target: target) })
    }

    private func requestTrackEdit(_ request: TrackEdit, preview: [SoundDeskProject.Track]? = nil,
                                  expand: UUID? = nil, collapseSelection: SoundDeskProject.Row.ID? = nil) {
        guard !recordingBusy, audioReady, pendingTrackMove == nil, pendingTimingEdit == nil, pendingClipEdit == nil,
              !historyPending else { return }
        if playback.editTracks(request) {
            pendingTrackMove = PendingTrackMove(operation: request.operation, tracks: preview, parent: expand,
                                                collapseSelection: collapseSelection)
        } else {
            submitAudio(false)
        }
    }

    private func finishTrackEdit(_ reply: SoundDeskPlayback.TrackMoveReply) {
        guard let pendingTrackMove else { return }
        self.pendingTrackMove = nil
#if WORKFLOW_EVIDENCE
        // The playback monitor can outlive the scenario value it captured at mount.
        let gutterStage: TimelineGroupGutterStage? = switch pendingTrackMove.operation {
        case .group: .prepare
        case .ungroup: .finish
        default: nil
        }
        defer {
            if let gutterStage {
                let error = reply.error ?? (reply.tracks == nil ? "The track edit returned no published tracks." : nil)
                displaySnapshot.workflowGutterEdit = .init(fixture: workflowFixture, stage: gutterStage, error: error)
            }
        }
#endif
        if let error = reply.error {
            playbackError = error
            return
        }
        guard let tracks = reply.tracks ?? pendingTrackMove.tracks else { return }
        previewTracks = tracks
        engineTrackIDs = Set(tracks.map(\.id))
        if pendingTrackMove.operation == .midiInput { return }
        modulationRevision &+= 1
        if reply.tracks != nil { restoreTrackControls(tracks) }
        if let parent = pendingTrackMove.parent { collapsedTracks.remove(parent) }
        if let selection = reply.selection {
            selectedTracks = Set(selection)
        } else if reply.tracks != nil {
            let rows = selectableTrackRows(in: tracks)
            if !selectedTracks.isSubset(of: rows) {
                selectedTracks.formIntersection(rows)
                if let fallback = pendingTrackMove.collapseSelection { selectedTracks.insert(fallback) }
            }
        }
        selectedClips.formIntersection(tracks.lazy.flatMap(\.clips).map(\.id))
    }

    private func restoreTrackControls(_ tracks: [SoundDeskProject.Track]) {
        collapsedTracks = Set(tracks.filter { $0.groupCollapsed == true }.map(\.id))
        let rows = project.visibleRows(collapsed: [], in: tracks)
        mutedTracks = Set(rows.filter(\.muted).map(\.id))
        soloedTracks = Set(rows.filter(\.soloed).map(\.id))
        trackGain.removeAll()
        trackPan.removeAll()
        armedTracks.formIntersection(rows.map(\.id))
        inputMonitors.formIntersection(tracks.filter { $0.kind == nil || $0.kind == "audio" }.map(\.id))
        inputRoutes = inputRoutes.filter { input in tracks.contains { $0.id == input.key } }
    }

    private func selectableTrackRows(in tracks: [SoundDeskProject.Track]) -> Set<SoundDeskProject.Row.ID> {
        var ids = Set(project.visibleRows(collapsed: collapsedTracks, in: tracks).map(\.id))
        if workspace == .timeline, lowerPane == .editor, let id = lowerEditorTrack,
           let track = tracks.first(where: { $0.id == id }), let subtracks = track.beat?.subtracks {
            ids.formUnion(subtracks.map { .init(track: id, subtrack: $0.id) })
        }
        return ids
    }

    private func restoreLoop(from revision: SoundDeskProject) {
        if let loop = revision.transport.loop, loop.startFrame < loop.endFrame {
            loopEnabled = loop.enabled
            loopRange = loop.startFrame...loop.endFrame
        } else {
            loopEnabled = false
            let end = frame(at: revision.clock.initialBeatSeconds * Double(revision.beatsPerBar))
            loopRange = 0...max(1, min(lastSeekFrame, end))
        }
        reflectedLoop = loopState
    }

    private func requestHistory(redo: Bool) {
        guard acceptsEditShortcut, canEditTracks, redo ? canRedo : canUndo else { return }
        if playback.changeHistory(redo: redo) {
            historyPending = true
        } else {
            submitAudio(false)
        }
    }

    private func finishHistory(_ reply: SoundDeskPlayback.TimingReply) {
        historyPending = false
        if let error = reply.error {
            playbackError = error
        } else if let revision = reply.project {
            timingProject = revision
            modulationRevision &+= 1
            catalogAssets = revision.assets
            previewTracks = revision.tracks
            engineTrackIDs = Set(revision.tracks.map(\.id))
            restoreTrackControls(revision.tracks)
            masterGain = revision.master.gainDb
            restoreLoop(from: revision)
            editedPatterns.removeAll()
            selectedTracks.formIntersection(selectableTrackRows(in: previewTracks))
            selectedClips.formIntersection(previewTracks.lazy.flatMap(\.clips).map(\.id))
            timeRange = nil
            pruneArrangementSelection(in: revision)
        }
    }

    private func canGroup(_ selection: Set<SoundDeskProject.Row.ID>) -> Bool {
        !selection.isEmpty && selection.allSatisfy { $0.subtrack == nil }
            && !previewTracks.contains { $0.kind == "return" && selection.contains(.init(track: $0.id)) }
    }

    private func selectedGroup(in selection: Set<SoundDeskProject.Row.ID>) -> UUID? {
        guard selection.count == 1, let row = selection.first, row.subtrack == nil,
              previewTracks.contains(where: { $0.id == row.track && $0.kind == "group" }) else { return nil }
        return row.track
    }

    private func groupTracks(_ selection: Set<SoundDeskProject.Row.ID>) {
        guard canEditTracks, canGroup(selection) else { return }
        requestTrackEdit(.init(operation: .group, selection: selection.map(\.track),
                               trackId: UUID()))
    }

    private func ungroupTracks(_ selection: Set<SoundDeskProject.Row.ID>) {
        guard canEditTracks, let group = selectedGroup(in: selection) else { return }
        requestTrackEdit(.init(operation: .ungroup, trackId: group))
    }

    private var selectedBeatIndex: Int? {
        let parents = Set(selectedTracks.map(\.track))
        guard parents.count == 1, let parent = parents.first else { return nil }
        return previewTracks.firstIndex { $0.id == parent && $0.kind == "beat" }
    }

    private func canPerformTrackCommand(_ action: TrackCommand) -> Bool {
        guard canEditTracks else { return false }
        switch action {
        case .addAudio, .addMIDI, .addBeat, .addGroup, .addReturn:
            return true
        case .addSubtrack: return selectedBeatIndex != nil
        case .rename: return selectedTracks.count == 1
        case .duplicate, .delete, .mute, .solo: return !selectedTracks.isEmpty
        case .bounce: return canBounceTracks(selectedTracks)
        case .group: return canGroup(selectedTracks)
        case .ungroup: return selectedGroup(in: selectedTracks) != nil
        }
    }

    private func performTrackCommand(_ action: TrackCommand) {
        guard acceptsEditShortcut, canPerformTrackCommand(action) else { return }
        switch action {
        case .addAudio: addTrack(kind: "audio")
        case .addMIDI: addTrack(kind: "midi")
        case .addBeat: addTrack(kind: "beat")
        case .addGroup: addTrack(kind: "group")
        case .addReturn: addTrack(kind: "return")
        case .addSubtrack:
            if let index = selectedBeatIndex { addBeatSubtrack(to: index) }
        case .rename:
            if lowerPane == .editor, keyboardFocus == .editor, let track = editorTrack,
               let selected = selectedTracks.first, selected.track == track.id, let subtrack = selected.subtrack {
                renameBeatEditorSubtrack(subtrack, on: track)
            } else if let row = project.visibleRows(collapsed: [], in: previewTracks)
                .first(where: { selectedTracks.contains($0.id) }) {
                beginRename(row)
            }
        case .duplicate: duplicateTrack()
        case .bounce: bounceTracks(selectedTracks)
        case .group: groupTracks(selectedTracks)
        case .ungroup: ungroupTracks(selectedTracks)
        case .mute, .solo:
            requestTrackEdit(.init(operation: .mix, targets: Array(selectedTracks), mute: action == .mute))
        case .delete: deleteTracks(selectedTracks)
        }
    }

    private func trackBounceRequest(_ selection: Set<SoundDeskProject.Row.ID>) -> TimelineClipCommandRequest {
        let tracks = previewTracks.map(\.id).filter { selection.contains(.init(track: $0)) }
        return .init(action: .bounce, clips: [], primary: nil, track: tracks.first, frame: 0,
                     bounceTracks: tracks)
    }

    private func canBounceTracks(_ selection: Set<SoundDeskProject.Row.ID>) -> Bool {
        canEditTracks && !arrangementDragging && catalogDrag == nil && normalizationRequest == nil
            && playback.canPerform(trackBounceRequest(selection))
    }

    private func bounceTracks(_ selection: Set<SoundDeskProject.Row.ID>) {
        guard acceptsEditShortcut, canBounceTracks(selection) else { return }
        submitClipPlacement(.init(tracks: [], clips: [], command: trackBounceRequest(selection)))
    }

    private func beginRename(_ row: SoundDeskProject.Row) {
        guard canEditTracks, !arrangementDragging else { return }
        if workspace == .mixer { selectMixerChannel(row.id, extend: false) }
        else {
            clearSelection()
            selectedTracks = [row.id]
        }
        if row.id.subtrack != nil { collapsedTracks.remove(row.id.track) }
        startTrackRename(row.id, name: row.name, in: .trackHeader)
    }

    private func startTrackRename(_ row: SoundDeskProject.Row.ID, name: String, in location: TrackNameEdit.Location) {
        keyboardFocus = nil
        trackRename = TrackNameEdit(row: row, original: name, location: location)
    }

    private func finishTrackRename(_ proposedName: String? = nil, expected: UUID? = nil) {
        guard let rename = trackRename, expected == nil || rename.id == expected else { return }
        trackRename = nil
        if let name = proposedName?.trimmingCharacters(in: .whitespacesAndNewlines),
           !name.isEmpty, name != rename.original {
            requestTrackEdit(.init(operation: .rename, trackId: rename.row.track,
                                   subtrackId: rename.row.subtrack, name: name))
        }
    }

    private func deleteTracks(_ selection: Set<SoundDeskProject.Row.ID>) {
        let tracks = selection.filter { $0.subtrack == nil }.map(\.track)
        if !tracks.isEmpty {
            requestTrackEdit(.init(operation: .delete, selection: tracks))
        } else if let parent = selection.first?.track, selection.allSatisfy({ $0.track == parent }) {
            requestTrackEdit(.init(operation: .deleteSubtracks, selection: selection.compactMap(\.subtrack),
                                   trackId: parent))
        }
    }

    private var extendsSelection: Bool {
        let modifiers = SoundDeskInput.event?.modifierFlags ?? SoundDeskEvent.modifierFlags
        return !modifiers.intersection([.shift, .command]).isEmpty
    }

    private func toggleSelection<ID: Hashable>(_ id: ID, in selection: inout Set<ID>) {
        if selection.remove(id) == nil { selection.insert(id) }
    }

    private func clearClipSelection() {
        selectedClips.removeAll()
        primaryClipID = nil
        timeRange = nil
    }

    private func setTrackSelection(_ selection: Set<SoundDeskProject.Row.ID>, master: Bool = false) {
        if selectedTracks != selection || mixerMasterSelected != master {
            clearClipSelection()
        }
        selectedTracks = selection
        mixerMasterSelected = master
    }

    private func selectTrack(_ id: SoundDeskProject.Row.ID) {
        finishTrackRename()
        lowerEditorTrack = nil
        recordingTrack = id
        arrangementSelection.removeAll()
        timeRange = nil
        if extendsSelection {
            var selection = selectedTracks
            toggleSelection(id, in: &selection)
            setTrackSelection(selection)
        } else {
            setTrackSelection([id])
            if workspace == .timeline { clearClipSelection() }
        }
    }

    private func selectTrackFromTimelineLane(_ id: SoundDeskProject.Row.ID) {
        selectTrack(id)
        clipKeyboardScope = .timeline
        keyboardFocus = .timeline
    }

    private func selectTrackFromPanel(_ id: SoundDeskProject.Row.ID, mixer: Bool = false) {
        if !extendsSelection, selectedTracks.contains(id), !selectedClips.isEmpty {
            finishTrackRename()
            recordingTrack = id
        } else if mixer {
            selectMixerChannel(id)
        } else {
            selectTrack(id)
        }
        if workspace == .timeline {
            clipKeyboardScope = .trackHeader(id)
            keyboardFocus = .timeline
        } else {
            trackPanelFocus = id
        }
    }

    #if os(macOS)
    private func handleTrackHeaderKey(_ event: NSEvent) -> Bool {
        if event.keyCode == 48 {
            // AppKit and SwiftUI handle Tab. Timeline also keeps an explicit click scope.
            if case .trackHeader = clipKeyboardScope { clipKeyboardScope = nil }
            return false
        }
        guard let track = trackNavigationOwner, let key = event.charactersIgnoringModifiers,
              event.modifierFlags.intersection([.shift, .option, .control, .command]).isEmpty else { return false }
        let forward: Bool
        switch key {
        case String(KeyEquivalent.leftArrow.character), String(KeyEquivalent.upArrow.character): forward = false
        case String(KeyEquivalent.rightArrow.character), String(KeyEquivalent.downArrow.character): forward = true
        default: return false
        }
        guard navigateTracks(from: track, forward: forward) == .handled else { return false }
#if WORKFLOW_EVIDENCE
        displaySnapshot.workflowTrackArrowCount += 1
#endif
        return true
    }
    #endif

    private var trackNavigationOwner: SoundDeskProject.Row.ID? {
        guard canEditTracks, trackRename == nil, !selectedTracks.isEmpty,
              catalogDrag == nil, installedEffectDrag == nil, returnDrag?.held != true else { return nil }
        if workspace != .timeline { return trackPanelFocus }
        if case .trackHeader(let row) = clipKeyboardScope { return row }
        return nil
    }

    private func navigateTracks(from id: SoundDeskProject.Row.ID, forward: Bool) -> KeyPress.Result {
        guard trackNavigationOwner == id, SoundDeskEvent.pressedMouseButtons == 0 else { return .ignored }
        let returning = previewTracks.contains { $0.id == id.track && $0.kind == "return" }
        let rows: [SoundDeskProject.Row]
        switch workspace {
        case .timeline:
            rows = returning ? timelineReturnRows(in: previewTracks)
                             : timelineRows(in: previewTracks, collapsed: collapsedTracks)
        case .instrument:
            rows = project.visibleRows(collapsed: collapsedTracks, in: previewTracks)
        case .mixer:
            let returns = Set(previewTracks.filter { $0.kind == "return" }.map(\.id))
            rows = project.visibleRows(collapsed: collapsedTracks, in: previewTracks)
                .filter { returns.contains($0.id.track) == returning }
        }
        if let next = adjacentUnit(in: rows.map(\.id), selected: selectedTracks, forward: forward) {
            var transaction = Transaction(animation: nil)
            transaction.disablesAnimations = true
            withTransaction(transaction) {
                if workspace == .mixer {
                    selectMixerChannel(next, extend: false)
                    if !mixerDropArea.showsChannel(next) {
                        if returning { mixerReturnScroll.scrollTo(id: next) }
                        else { mixerSourceScroll.scrollTo(id: next) }
                        trackPanelFocus = next
                    }
                } else {
                    selectTrack(next)
                    if let index = rows.firstIndex(where: { $0.id == next }) {
                        let revealed = revealTrackHeader(at: index, inReturnBank: workspace == .timeline && returning)
                        if workspace == .instrument && revealed { trackPanelFocus = next }
                    }
                }
                if workspace == .timeline { clipKeyboardScope = .trackHeader(next) }
            }
        }
        return .handled
    }

    private func revealTrackHeader(at index: Int, inReturnBank: Bool) -> Bool {
        if inReturnBank {
            let height = returnBankLayout(height: workspaceHeight, count: timelineReturnCount).height
            guard let offset = trackHeaderRevealOffset(row: index, rowHeight: rowHeight,
                                                        offset: returnScrollOffset, viewportHeight: height) else { return false }
            returnScrollPosition.scrollTo(y: offset)
            return true
        }
        let top = workspace == .timeline ? laneTop : rulerHeight + 1
        guard let offset = trackHeaderRevealOffset(row: index, rowHeight: rowHeight,
                                                    offset: verticalOffset, viewportHeight: scrollingTrackBottom - top) else { return false }
        let target = min(offset, verticalScrollLimit)
        guard target != verticalOffset else { return false }
        verticalScrollPosition.scrollTo(y: target)
        return true
    }

    private func handleEscape() -> Bool {
        guard playbackError == nil, !beatEditorReordering else { return false }
        if editorPlayheadDrag.cancel() { return true }
        if lowerEditorGestureActive {
            lowerEditorGestureCancellation += 1
        } else if preparingFinderDrop != nil || finderHover != nil {
            endFinderDrop()
        } else if let drag = installedEffectDrag {
            cancelledInstalledEffect = drag.pointer.id
            endInstalledEffectDrag()
        } else if editorResize != nil {
            editorResizeCancelled = true
        } else if catalogResize != nil {
            catalogResizeCancelled = true
        } else if beatStrokeActive {
            beatStrokeCancellation += 1
        } else if catalogDrag != nil {
            cancelCatalogDrag()
        } else if trackRename != nil {
            finishTrackRename()
        } else if arrangementDragging {
            arrangementCancellation += 1
        } else if signaturePreview != nil {
            signatureCancellation += 1
            signaturePreview = nil
        } else if selectionDrag != nil {
            cancelSelectionDrag()
        } else if clipDrag != nil || samplerClipDrag != nil {
            cancelClipDrag()
        } else if trackDragSelection != nil {
            cancelTrackDrag()
        } else {
            if workspace == .mixer {
                guard !selectedTracks.isEmpty || mixerMasterSelected else { return false }
                selectMixerChannel(nil, master: false)
                return true
            }
            if workspace == .timeline, lowerPane == .editor, let track = editorTrack,
               !selectedTracks.isEmpty, selectedTracks.allSatisfy({ $0.track == track.id && $0.subtrack != nil }) {
                selectedTracks.removeAll()
                beatEditorHeaderFocused = false
                lowerEditorTrack = track.id
                return true
            }
            if !selectedClips.isEmpty || timeRange != nil {
                clearClipSelection()
                return true
            }
            guard !selectedTracks.isEmpty || mixerMasterSelected || !arrangementSelection.isEmpty else { return false }
            clearSelection()
        }
        return true
    }

    private func clearSelection() {
        finishTrackRename()
        lowerEditorTrack = nil
        selectedTracks.removeAll()
        mixerMasterSelected = false
        clearClipSelection()
        arrangementSelection.removeAll()
    }

    private func deleteTimelineSelection(unmodified: Bool) -> Bool {
        let fromAudioEditor: Bool
        if keyboardFocus == .editor {
            guard lowerPane == .editor, let track = editorTrack else { return false }
            if track.kind == "beat" {
                guard (!unmodified || beatEditorHeaderFocused), canEditLowerEditor, acceptsEditShortcut,
                      !lowerEditorGestureActive, !beatStrokeActive,
                      !selectedTracks.isEmpty, selectedTracks.allSatisfy({ $0.track == track.id && $0.subtrack != nil })
                else { return false }
                deleteTracks(selectedTracks)
                return true
            }
            guard track.kind == nil || track.kind == "audio" else { return false }
            fromAudioEditor = true
        } else {
            if deleteTimeRange() || deleteArrangementSelection() { return true }
            guard keyboardFocus == .timeline, clipKeyboardScope == .timeline else { return false }
            fromAudioEditor = false
        }
        guard unmodified, acceptsEditShortcut, !lowerEditorGestureActive,
              canPerformClipCommand(.delete, fromEditor: fromAudioEditor) else { return false }
        performClipCommand(.delete, fromEditor: fromAudioEditor)
        return true
    }

    private func deleteArrangementSelection() -> Bool {
        guard !arrangementSelection.isEmpty, !arrangementDragging, canEditTracks, !playing else { return false }
        let events = TimelineArrangementEdit.Lane.allCases.flatMap { TimelineArrangement.events(in: currentProject, lane: $0) }
        let deletable = events.filter { arrangementSelection.contains($0.id) && !$0.isProtected }.map(\.id)
        guard !deletable.isEmpty else { return false }
        requestTimingEdit(.arrangement(.init(operation: .delete, items: deletable)))
        arrangementSelection.removeAll()
        return true
    }

    private func deleteTimeRange() -> Bool {
        guard let range = timeRange, canEditTracks else { return false }
        if hasClips(in: range) {
            let edit = TimelineClipPlacement.RangeEdit(sources: range.tracks, start: range.start, end: range.end)
            submitClipPlacement(.init(tracks: [], clips: [], range: edit))
        } else {
            timeRange = nil
        }
        return true
    }

#if os(iOS) && targetEnvironment(simulator)
    private func captureReopenedEditors() async {
        do {
            guard let expected = project.display?.editorViewports else { throw CocoaError(.fileReadUnknown) }
            switchWorkspace(.timeline)
            for (editor, before) in [("audio", expected.audio), ("midi", expected.midi), ("beat", expected.beat)] {
                guard let before, before.scroll > 0,
                      let track = project.tracks.first(where: { $0.kind == editor && !$0.clips.isEmpty }),
                      let clip = track.clips.first else { throw CocoaError(.fileReadCorruptFile) }
                showLowerEditor(for: clip, track: .init(track: track.id))
                try await TouchWorkflow.capture(editor + "-viewport-project-reopened")
                let after = editor == "audio" ? editorViewports.audio
                    : editor == "midi" ? editorViewports.midi : editorViewports.beat
                guard let after, before.matches(after) else {
                    throw AudioPreferences.Error(message: "Project reopen did not restore the " + editor + " editor.")
                }
            }
            try Data().write(to: URL.documentsDirectory.appending(path: "editor-reopen-verified"), options: .atomic)
        } catch {
            try? Data(String(describing: error).utf8).write(to: URL.documentsDirectory.appending(path: "failure"))
        }
    }
#endif

    private var beatTicksPerSecond: Double {
        displayClock.referenceTick(frame: Double(currentProject.sampleRateHz))
    }

    private var editorViewports: ProjectEditorViewports {
        let audio = audioViewport.pendingView ?? audioViewport.scale.map {
            ProjectEditorViewport(zoom: $0, scroll: audioViewport.offset / $0,
                                  verticalZoom: exp2(audioViewport.waveformZoom), verticalScroll: nil)
        }
        let midi = pianoViewport.pendingView ?? pianoViewport.unit.map {
            ProjectEditorViewport(zoom: $0 * Double(currentProject.sampleRateHz), scroll: pianoViewport.offset.x / $0 / Double(currentProject.sampleRateHz),
                                  verticalZoom: pianoViewport.noteHeight, verticalScroll: pianoViewport.offset.y)
        }
        let beat = beatViewport.pendingView ?? beatViewport.scale.map {
            ProjectEditorViewport(zoom: $0 * beatTicksPerSecond, scroll: beatViewport.x / $0 / beatTicksPerSecond,
                                  verticalZoom: 1, verticalScroll: beatViewport.y)
        }
        return .init(audio: audio, midi: midi, beat: beat)
    }

    private func restoreEditorViewports(_ saved: ProjectEditorViewports) {
        if let audio = saved.audio, audio.valid {
            audioViewport.pendingView = audio
            audioViewport.offset = audio.scroll * audio.zoom
            audioViewport.waveformZoom = min(3, max(0, log2(audio.verticalZoom)))
        }
        if let midi = saved.midi, midi.valid {
            pianoViewport.pendingView = midi
            pianoViewport.offset = CGPoint(x: midi.scroll * midi.zoom, y: midi.verticalScroll ?? 0)
            pianoViewport.noteHeight = min(2, max(0.5, midi.verticalZoom))
        }
        if let beat = saved.beat, beat.valid {
            beatViewport.pendingView = beat
            beatViewport.scroll(to: beat.scroll * beat.zoom, scale: nil)
            beatViewport.y = beat.verticalScroll ?? 0
        }
    }

    private func rememberEditorViewports() {
        if let editorViewportFolder {
            EditorViewportPreferences(views: editorViewports, baseline: editorViewportBaseline)
                .save(for: editorViewportFolder)
        }
    }

    private var savedDisplay: SoundDeskProject.Display {
        let defaults = SoundDeskDefaults.shared.timelineDisplay
        let vertical = workspace == .timeline ? Double(verticalOffset)
            : displaySnapshot.display?.verticalScrollPoints ?? defaults.verticalScrollPoints
        return .init(trackHeight: .init(trackSize), horizontalZoom: zoom,
                     horizontalScrollSeconds: Double(horizontalOffset) / zoom, verticalScrollPoints: vertical,
                     arrangementExpanded: arrangementExpanded,
                     timelineEditorHeightPoints: savedEditorHeight > 0 ? savedEditorHeight : defaults.timelineEditorHeightPoints,
                     editorViewports: editorViewports)
    }

    private func restoreDisplay(_ display: SoundDeskProject.Display?) {
        let defaults = SoundDeskDefaults.shared.timelineDisplay
        zoom = project.initialZoom
        trackSize = display?.trackHeight?.value ?? defaults.trackHeight.value
        savedEditorHeight = display?.timelineEditorHeightPoints ?? defaults.timelineEditorHeightPoints
        arrangementExpanded = display?.arrangementExpanded ?? defaults.arrangementExpanded
        horizontalOffset = min(CGFloat.greatestFiniteMagnitude, (display?.horizontalScrollSeconds ?? defaults.horizontalScrollSeconds) * zoom)
        verticalOffset = display?.verticalScrollPoints ?? defaults.verticalScrollPoints
        scrollPosition = ScrollPosition(x: horizontalOffset)
        verticalScrollPosition = ScrollPosition(y: verticalOffset)
    }

    private var exportSelection: ExportSelection? {
        guard canTogglePanels, previewTracks.contains(where: { !$0.clips.isEmpty }) else { return nil }
        let loop = loopEnabled && loopRange.lowerBound < loopRange.upperBound
            ? loopRange.lowerBound..<loopRange.upperBound : nil
        return .init(loop: loop, time: timeRange.map { $0.start..<$0.end }, clips: selectedClips)
    }

    private func hasClips(in range: ClipTimeRange) -> Bool {
        previewTracks.contains { track in
            range.tracks.contains(track.id) && track.clips.contains {
                $0.startFrame < range.end && $0.endFrame > range.start
            }
        }
    }

    private enum ClipKeyboardScope: Equatable {
        case timeline
        case editor
        case trackHeader(SoundDeskProject.Row.ID)
    }

    private func focusLowerEditor() {
        beatEditorHeaderFocused = false
        clipKeyboardScope = .editor
        keyboardFocus = .editor
    }

    private func focusTimelineClipboard(_ point: CGPoint) {
        midiNoteClipboardFocused = false
        let inClipArea = point.x >= headerWidth + gutter && timelineDropRowIndex(at: point) != nil
        clipKeyboardScope = inClipArea ? .timeline : nil
        if inClipArea { keyboardFocus = .timeline }
        else if keyboardFocus == .editor { keyboardFocus = nil }
    }

    private var focusedClipEditorTrack: SoundDeskProject.Track? {
        guard lowerPane == .editor, keyboardFocus == .editor, clipKeyboardScope == .editor else { return nil }
        return editorTrack
    }

    private func clipEditorEditMenu(for trackID: UUID?) -> EditorEditMenu {
        EditorEditMenu(items: .init(target: .init(
            canPerform: { action in trackID != nil && canPerformEdit(action, editorTrackID: trackID) },
            perform: { action in
                guard let trackID else { return }
                performEdit(action, editorTrackID: trackID)
            }
        ), canDelete: {
            trackID != nil && clipEditingAvailable(editorTrackID: trackID) && canPerformClipCommand(.delete, fromEditor: true)
        }) {
            guard let trackID, clipEditingAvailable(editorTrackID: trackID) else { return }
            focusLowerEditor()
            performClipCommand(.delete, fromEditor: true)
        })
    }

    private func clipEditingAvailable(editorTrackID: UUID?) -> Bool {
        guard workspace == .timeline, !lowerEditorGestureActive, !beatStrokeActive, !beatEditorReordering,
              catalogDrag == nil, finderHover == nil, !arrangementDragging, arrangementSelection.isEmpty,
              !SoundDeskInput.sheet, !SoundDeskInput.modal else { return false }
        if let editorTrackID {
            return canEditLowerEditor && lowerPane == .editor && editorTrack?.id == editorTrackID
        }
        return canEditTracks && (lowerPane != .editor || !midiNoteClipboardFocused)
    }

    private func selectAllClipSources(editorTrackID: UUID?) -> [SoundDeskProject.Clip]? {
        if editorTrackID != nil { return editorTrack?.clips }
        if let track = focusedClipEditorTrack { return track.clips }
        guard clipKeyboardScope == .timeline, keyboardFocus == .timeline else { return nil }
        return previewTracks.flatMap(\.clips)
    }

    private func canPerformEdit(_ action: EditAction, editorTrackID: UUID? = nil) -> Bool {
        guard clipEditingAvailable(editorTrackID: editorTrackID) else { return false }
        return switch action {
        case .cut: timeRange.map(hasClips) ?? !selectedClips.isEmpty
        case .copy: !selectedClips.isEmpty || timeRange.map(hasClips) == true
        case .paste: SoundDeskPasteboard.shared.clipToken.map(playback.canPasteClips) == true
        case .pasteReplace: false
        case .selectAll: selectAllClipSources(editorTrackID: editorTrackID) != nil
        }
    }

    private func performEdit(_ action: EditAction, editorTrackID: UUID? = nil) {
        guard canPerformEdit(action, editorTrackID: editorTrackID) else { return }
        if editorTrackID != nil { focusLowerEditor() }
        switch action {
        case .selectAll:
            guard let clips = selectAllClipSources(editorTrackID: editorTrackID) else { return }
            primaryClipID = primaryClip.flatMap { clips.contains($0) ? $0.id : nil } ?? clips.first?.id
            selectedClips = Set(clips.map(\.id))
            timeRange = nil
            if clipKeyboardScope == .timeline, editorTrackID == nil { selectTracksForClips() }
        case .paste:
            let destination = editorTrackID ?? focusedClipEditorTrack?.id ?? selectedTrackIndex.map { previewTracks[$0].id }
                ?? primaryClip.flatMap { clip in previewTracks.first { $0.clips.contains { $0.id == clip.id } }?.id }
            if let token = SoundDeskPasteboard.shared.clipToken, playback.pasteClips(token, to: destination, at: playhead) {
                pendingClipPlacement = .init(request: .init(tracks: [], clips: []))
            }
        case .cut, .copy:
            guard let selection = clipClipboardSelection(for: action) else { return }
            if action == .cut {
                submitClipPlacement(.init(tracks: [], clips: [], cut: selection))
            } else if let token = playback.copyClips(selection) {
                SoundDeskPasteboard.shared.writeClipToken(token)
            }
        case .pasteReplace: break
        }
    }

    private func clipClipboardSelection(for action: EditAction) -> TimelineClipPlacement.ClipboardSelection? {
        if let range = timeRange, hasClips(in: range) {
            return .range(tracks: range.tracks, start: range.start, end: range.end)
        }
        guard !selectedClips.isEmpty, action != .cut || timeRange == nil else { return nil }
        return .clips(Array(selectedClips))
    }

    private func pruneArrangementSelection(in project: SoundDeskProject) {
        guard !arrangementSelection.isEmpty else { return }
        let events = TimelineArrangementEdit.Lane.allCases.flatMap { TimelineArrangement.events(in: project, lane: $0) }
        let previous = arrangementSelection
        arrangementSelection = Set(events.compactMap { event in
            if previous.contains(event.id) { return event.id }
            let origin = TimelineArrangementEdit.Item(lane: event.id.lane, id: nil)
            return event.isProtected && previous.contains(origin) ? event.id : nil
        })
    }

    private func selectTrackForContextMenu(at point: CGPoint) {
        guard canEditTracks, (0..<headerWidth).contains(point.x), point.y >= laneTop else { return }
        if let row = returnRow(at: point) {
            if !selectedTracks.contains(row.id) {
                arrangementSelection.removeAll()
                setTrackSelection([row.id])
            }
            return
        }
        guard point.y < scrollingTrackBottom else { return }
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        let index = Int((point.y - laneTop + verticalOffset) / rowHeight)
        if rows.indices.contains(index), !selectedTracks.contains(rows[index].id) {
            arrangementSelection.removeAll()
            setTrackSelection([rows[index].id])
        }
    }

    @ViewBuilder
    private func trackContextMenu(_ row: SoundDeskProject.Row) -> some View {
        let selection: Set<SoundDeskProject.Row.ID> = selectedTracks.contains(row.id) ? selectedTracks : [row.id]
        let index = previewTracks.firstIndex { $0.id == row.id.track }
        let kind = index.map { previewTracks[$0].kind ?? "audio" }
        if row.id.subtrack == nil {
            if kind == "audio" {
                inputPicker(row, label: "Input")
                Divider()
            } else if kind == "midi", let index {
                Menu("MIDI Input") { midiInputChoices(previewTracks[index]) }
                Divider()
            } else if kind == "group" {
                trackCreationContextMenu(parent: row.id.track)
                Divider()
            } else if kind == "beat", let index {
                trackContextButton(.addSubtrack) { addBeatSubtrack(to: index) }
                Divider()
            }
        }

        trackContextButton(.rename, enabled: selection.count == 1) {
            guard canEditTracks, selection == [row.id] else { return }
            beginRename(row)
        }

        trackContextButton(.duplicate) {
            guard canEditTracks else { return }
            selectedTracks = selection
            duplicateTrack()
        }

        if row.id.subtrack == nil {
            trackContextButton(.bounce, enabled: canBounceTracks(selection)) { bounceTracks(selection) }
            Divider()
            trackContextButton(.group, enabled: canGroup(selection)) { groupTracks(selection) }
            trackContextButton(.ungroup, enabled: selectedGroup(in: selection) != nil) {
                ungroupTracks(selection)
            }
        }

        Divider()
        trackContextButton(.delete, role: .destructive) {
            guard canEditTracks else { return }
            deleteTracks(selection)
        }
    }

    @ViewBuilder
    private func trackCreationContextMenu(parent: UUID?) -> some View {
        trackContextButton(.addAudio) { addTrack(kind: "audio", parent: parent) }
        trackContextButton(.addMIDI) { addTrack(kind: "midi", parent: parent) }
        trackContextButton(.addBeat) { addTrack(kind: "beat", parent: parent) }
        Divider()
        trackContextButton(.addGroup) { addTrack(kind: "group", parent: parent) }
        if parent == nil {
            trackContextButton(.addReturn) { addTrack(kind: "return") }
        }
    }

    private func trackContextButton(_ action: TrackCommand, enabled: Bool = true,
                                    role: ButtonRole? = nil, perform: @escaping () -> Void) -> some View {
        Button(action.rawValue, role: role, action: perform)
            .keyboardShortcut(action.shortcut)
            .disabled(!canEditTracks || !enabled)
    }

    private func trackDragGesture(from track: SoundDeskProject.Row) -> some Gesture {
        DragGesture(minimumDistance: 4, coordinateSpace: .named(Self.timelineCoordinates))
            .updating($draggingTrack) { _, active, _ in active = true }
            .onChanged { drag in
                guard !recordingBusy, audioReady, !cancelledTrackDrag, !historyPending, pendingTrackMove == nil,
                      pendingTimingEdit == nil, pendingClipEdit == nil, clipDrag == nil else { return }
                if trackDragSelection == nil { beginTrackDrag(track, at: drag.startLocation) }
                trackDragPointer = drag.location
                updateTrackMovePreview(at: drag.location)
            }
            .onEnded { drag in
                defer { clearTrackDrag() }
                guard !cancelledTrackDrag, let selection = trackDragSelection,
                      let move = previewTrackMove(at: drag.location) else { return }
                trackSnapFeedback.update(move.snap)
                commitTrackMove(selection, drop: move.drop, preview: move.tracks)
            }
    }

    private func beginTrackDrag(_ track: SoundDeskProject.Row, at point: CGPoint) {
        if !selectedTracks.contains(track.id) { setTrackSelection([track.id]) }
        let eligible = Set(previewTracks.filter { $0.kind != "return" }.map(\.id))
        let selection = Set(selectedTracks.filter { $0.subtrack == nil }.map(\.track)).intersection(eligible)
        trackDragSelection = selection
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        var movingDepth: Int?
        for (index, row) in rows.enumerated() {
            if let depth = movingDepth, row.depth <= depth { movingDepth = nil }
            if movingDepth == nil, selection.contains(row.id.track) { movingDepth = row.depth }
            if let movingDepth {
                trackDragOrigins[row.id] = .init(y: CGFloat(index) * rowHeight, ancestorCount: movingDepth)
            }
        }
        let start = point.y - laneTop + verticalOffset
        trackDragAnchor = (start, (trackDragOrigins[track.id]?.y ?? start) + rowHeight / 2)
    }

    private func commitTrackMove(_ selection: Set<UUID>, drop: TrackDrop, preview: [SoundDeskProject.Track]) {
        let request = TrackEdit(operation: .move, selection: previewTracks.map(\.id).filter(selection.contains),
                                parent: drop.parent,
                                before: drop.boundary < previewTracks.count ? previewTracks[drop.boundary].id : nil)
        requestTrackEdit(request, preview: preview, expand: drop.parent)
    }

#if WORKFLOW_EVIDENCE
    private func prepareWorkflowSubtrackRename(clip: UUID, location: TrackNameEdit.Location) async {
        let deadline = ContinuousClock.now + .seconds(8)
        var timelineAtTop = false
        var beatRevealRequested = false
        displaySnapshot.workflowSubtrackRenameState = "Waiting for the Beat clip and first subtrack."
        if location == .trackHeader { displaySnapshot.workflowTimelineRenameRevealedRow = false }
        repeat {
            if workspace == .timeline, lowerPane == .editor, selectedEditorClip?.id == clip,
               let track = editorTrack, let subtrack = track.beat?.subtracks.first {
                let row = SoundDeskProject.Row.ID(track: track.id, subtrack: subtrack.id)
                let visible: Bool
                if location == .trackHeader {
                    collapsedTracks.remove(track.id)
                    if !timelineAtTop {
                        // Exercise the overflow path at the compact window size.
                        timelineAtTop = abs(verticalOffset) <= 0.5
                        if !timelineAtTop { verticalScrollPosition.scrollTo(y: 0) }
                    }
                    let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
                    let viewport = scrollingTrackBottom - laneTop
                    if timelineAtTop, viewport > 0, let index = rows.firstIndex(where: { $0.id == row }) {
                        let top = CGFloat(index) * rowHeight - verticalOffset
                        visible = top >= -0.5 && top + rowHeight <= viewport + 0.5
                        if !visible, revealTrackHeader(at: index, inReturnBank: false) {
                            displaySnapshot.workflowTimelineRenameRevealedRow = true
                        }
                    } else {
                        visible = false
                    }
                } else {
                    if !beatRevealRequested {
                        beatViewport.workflowRevealFirstRow += 1
                        beatRevealRequested = true
                    }
                    let frame = beatEditorDropGeometry.rows[subtrack.id]
                    visible = frame.map { !$0.isEmpty && $0.height >= BeatEditorRows.rowHeight - 0.5 } ?? false
                }
                let editable = location == .trackHeader ? canEditTracks : canEditLowerEditor
                displaySnapshot.workflowSubtrackRenameState = "Subtrack visible: \(visible). Editable: \(editable)."
                if visible, editable, !Task.isCancelled {
                    if location == .trackHeader {
                        selectBeatEditorSubtrack(subtrack.id, on: track, extend: false)
                        startTrackRename(row, name: subtrack.name, in: .trackHeader)
                    } else {
                        renameBeatEditorSubtrack(subtrack.id, on: track)
                    }
                    displaySnapshot.workflowSubtrackRenameState = "Rename opened: \(trackRename?.matches(row, in: location) == true)."
                    return
                }
            }
            do { try await Task.sleep(for: .milliseconds(25)) } catch { return }
        } while !Task.isCancelled && ContinuousClock.now < deadline
    }

    private func workflowTimelineSelectionPoints(
        size: CGSize, rows: [SoundDeskProject.Row], scale: Double, bank: ReturnBankLayout
    ) -> [String: CGPoint] {
        if workflowScenario?.checkEditorFit == true, let id = workflowScenario?.editorClip,
           let index = rows.firstIndex(where: { $0.clips.contains { $0.id == id } }),
           let clip = rows[index].clips.first(where: { $0.id == id }) {
            let start = headerWidth + gutter + currentProject.seconds(clip.startFrame) * scale - horizontalOffset
            let end = start + currentProject.seconds(clip.lengthFrames) * scale
            let y = laneTop + (CGFloat(index) + 0.5) * rowHeight - verticalOffset
            guard y > laneTop, y < bank.top, start >= headerWidth + gutter, min(end, size.width) > start + 12 else {
                return [:]
            }
            return [id.uuidString: CGPoint(x: (start + min(size.width, end)) / 2, y: y)]
        }
        if workflowScenario?.timelineSelectionEffects == true {
            let blankY = laneTop + CGFloat(rows.count) * rowHeight - verticalOffset
            let masterY = size.height - masterHeight / 2
            guard blankY + 16 < bank.top, masterY > bank.top, size.width - 36 > headerWidth + gutter else { return [:] }
            return [
                "empty-lane": CGPoint(x: size.width - 36, y: (blankY + bank.top) / 2),
                "master-header": CGPoint(x: 50, y: masterY),
            ]
        }
        guard let audio = rows.first, let clip = audio.clips.first,
              let childIndex = rows.firstIndex(where: { $0.id.subtrack != nil }) else { return [:] }
        let blankX = size.width - 36
        let laneX = headerWidth + gutter
        let firstY = laneTop + 16 - verticalOffset
        let childY = firstY + CGFloat(childIndex) * rowHeight
        let emptyY = (laneTop + CGFloat(rows.count) * rowHeight - verticalOffset + bank.top) / 2
        let masterY = size.height - masterHeight / 2
        let clipLeft = laneX + currentProject.seconds(clip.startFrame) * scale - horizontalOffset
        let clipRight = laneX + currentProject.seconds(clip.endFrame) * scale - horizontalOffset
        let clipX = max(clipLeft, laneX) + 16
        let needsAllRows = workflowScenario?.selectionPanels == nil
        guard firstY > laneTop, !needsAllRows || (childY < bank.top && emptyY < bank.top - 8 && masterY > bank.top),
              clipX < min(clipRight - 8, size.width), blankX > max(laneX, clipRight) else { return [:] }
        var points = [
            "clip": CGPoint(x: clipX, y: firstY),
            "track-lane": CGPoint(x: blankX, y: firstY),
            "outside-clip": CGPoint(x: (blankX + clipRight) / 2, y: firstY + 8),
            "subtrack-lane": CGPoint(x: blankX, y: childY),
            "empty-header": CGPoint(x: 88, y: emptyY),
            "empty-lane": CGPoint(x: blankX, y: emptyY),
            "master-header": CGPoint(x: 50, y: masterY),
            "master-lane": CGPoint(x: blankX, y: masterY),
        ]
        if rows.count > 1, let second = rows[1].clips.first {
            let secondY = firstY + rowHeight
            let left = laneX + currentProject.seconds(second.startFrame) * scale - horizontalOffset
            let right = laneX + currentProject.seconds(second.endFrame) * scale - horizontalOffset
            let x = max(left, laneX) + 16
            if secondY < bank.top, x < min(right - 8, size.width), blankX > right {
                points["second-clip"] = CGPoint(x: x, y: secondY)
            }
        }
        for (target, icon) in [("beat-lane", "square.grid.3x3"), ("group-lane", "folder"), ("midi-lane", "pianokeys")] {
            if let index = rows.firstIndex(where: { $0.icon == icon }) {
                let y = firstY + CGFloat(index) * rowHeight
                if (laneTop..<bank.top).contains(y) { points[target] = CGPoint(x: blankX, y: y) }
            }
        }
        return points
    }

    private func prepareTrackKeyboardFixture(_ start: SoundDeskWorkflowScenario.TrackKeyboardStart) async {
        let deadline = ContinuousClock.now + .seconds(5)
        while !canEditTracks && ContinuousClock.now < deadline {
            do { try await Task.sleep(for: .milliseconds(25)) } catch { return }
        }
        guard canEditTracks else { return }
        selectedTracks.removeAll()
        if workspace == .mixer { mixerSourceScroll.scrollTo(x: 0) }
        else { verticalScrollPosition.scrollTo(y: 0) }
        workflowTrackProbe = start
    }

    @ViewBuilder
    private func workflowTrackNameProbe(_ row: SoundDeskProject.Row.ID, inMixer: Bool) -> some View {
        let keyboardProbe: SoundDeskWorkflowScenario.TrackKeyboardStart? = workflowTrackProbe.flatMap { probe in
            probe == workflowScenario?.trackKeyboard && probe.row == row && inMixer == (workspace == .mixer)
                ? probe : nil
        }
        let selectionProbe = workflowScenario?.timelineSelection == true && !inMixer
        if keyboardProbe != nil || selectionProbe {
            Color.clear
                .onGeometryChange(for: CGRect?.self, of: { geometry in
                    let frame = geometry.frame(in: .global)
                    var visible = CGRect(origin: .zero, size: frame.size)
                    for axis in [Axis.horizontal, .vertical] {
                        if let viewport = geometry.bounds(of: .scrollView(axis: axis)) {
                            visible = visible.intersection(viewport)
                        }
                    }
                    let center = CGPoint(x: frame.width / 2, y: frame.height / 2)
                    return visible.contains(center) ? frame : nil
                }) { frame in
                    if selectionProbe {
                        displaySnapshot.workflowTimelineSelectionHeaders[row] = frame.map {
                            CGPoint(x: $0.midX, y: $0.midY)
                        }
                    }
                    if let keyboardProbe, workflowTrackProbe == keyboardProbe {
                        displaySnapshot.workflowTrackHeader = frame.map { (keyboardProbe.request, $0) }
                    }
                }
                .allowsHitTesting(false)
        }
    }

    private func performWorkflowEdit(_ edit: SoundDeskWorkflowScenario.Editing) {
        switch edit {
        case .select(let row, let showEffects):
            if workspace == .mixer { selectMixerChannel(row, extend: false) }
            else { selectTrack(row) }
            if showEffects { savedLowerPane = LowerPane.effects.rawValue }
        case .inputMonitors(let pins, let row):
            verticalScrollPosition.scrollTo(edge: .top)
            mixerSourceScroll.scrollTo(edge: .leading)
            for pin in inputMonitors.subtracting(pins) { setInputMonitor(pin, enabled: false) }
            for pin in pins.subtracting(inputMonitors) { setInputMonitor(pin, enabled: true) }
            if workspace == .mixer { selectMixerChannel(row, extend: false) }
            else { selectTrack(row) }
        case .midiMonitor(let row, let mode):
            verticalScrollPosition.scrollTo(edge: .top)
            mixerSourceScroll.scrollTo(edge: .leading)
            if workspace == .mixer { selectMixerChannel(row, extend: false) }
            else { selectTrack(row) }
            setMIDIMonitor(row.track, mode: mode)
        case .add(let kind):
            addTrack(kind: kind)
        case .rename(let id, let name):
            guard let row = project.visibleRows(collapsed: [], in: previewTracks).first(where: { $0.id == id }) else { return }
            beginRename(row)
            finishTrackRename(name)
        case .reorder(let id, let before):
            if workspace == .mixer {
                moveMixerTracks([id], .init(parent: nil, before: before, entersGroup: false))
            } else if let boundary = previewTracks.firstIndex(where: { $0.id == before }),
                      let moved = SoundDeskProject.Track.moving([id], to: boundary, parent: nil, in: previewTracks) {
                commitTrackMove([id], drop: .init(boundary: boundary, parent: nil, entersGroup: false), preview: moved)
            }
        case .group(let rows):
            groupTracks(rows)
        case .ungroup(let group):
            ungroupTracks([.init(track: group)])
        case .remove(let rows):
            deleteTracks(rows)
        case .addSubtrack(let track):
            if let index = previewTracks.firstIndex(where: { $0.id == track }) { addBeatSubtrack(to: index) }
        case .reorderSubtrack(let track, let subtrack, let index):
            reorderMixerSubtracks(track, [subtrack], index)
        case .createPattern(let track):
            let scale = 180.0
            let end = previewTracks.first(where: { $0.id == track })?.clips.map { $0.startFrame + $0.lengthFrames }.max() ?? 0
            let x = (Double(end) / Double(currentProject.sampleRateHz) + 2) * scale
            _ = createPattern(in: track, at: x, scale: scale, free: true, fromEditor: false)
        case .placeClip(let placement):
            if playback.preview(placement) != nil { submitClipPlacement(placement) }
        case .selectClips(let ids):
            selectedTracks.removeAll()
            selectedClips = Set(ids)
            primaryClipID = ids.first
            timeRange = nil
            arrangementSelection.removeAll()
            savedLowerPane = LowerPane.none.rawValue
            scrollPosition.scrollTo(x: 0)
            verticalScrollPosition.scrollTo(edge: .top)
        case .clipPower(let context):
            if let context {
                guard let track = previewTracks.first(where: { $0.clips.contains { $0.id == context } }),
                      let clip = track.clips.first(where: { $0.id == context }) else { return }
                performClipCommand(.mute, target: .init(clip: clip, track: .init(track: track.id)))
            } else {
                performClipCommand(.mute)
            }
        case .installProvider(let track, let owner, let entry, _):
            selectTrack(.init(track: track))
            requestTimingEdit(.catalogUnits(.init(kind: .components, entries: [entry], track: track, owner: owner)))
        case .instrument(let track, let edit):
            selectTrack(.init(track: track))
            requestTimingEdit(.catalogUnits(.init(kind: .components, entries: [], track: track, instrument: edit)))
        }
    }
#endif

    private var trackStackAnimation: Animation? {
        let reordering = trackDragPointer != nil || pendingTrackMove?.tracks != nil
        return reordering && !reduceMotion ? .easeOut(duration: 0.16) : nil
    }

    private func trackRowPosition(_ row: SoundDeskProject.Row, index: Int, inStack: Bool = false) -> TrackRowPosition {
        let rowY = CGFloat(index) * rowHeight
        let stackY = inStack ? rowY : 0
        if let pointer = trackDragPointer, let origin = trackDragOrigins[row.id] {
            return TrackRowPosition(y: origin.y + trackDragDelta(at: pointer) - stackY,
                                    dragging: true, animation: nil)
        }
        return TrackRowPosition(y: rowY - stackY, dragging: false, animation: trackStackAnimation)
    }

    private struct TimelineGutterPreview {
        let id: TrackGutterTarget
        let colors: [SoundDeskProject.RGB]
        let height: CGFloat
    }

    private func timelineGutterTarget(in rows: [SoundDeskProject.Row]) -> TimelineGutterPreview? {
        guard let parent = trackMovePreview?.drop.parent, trackDragPointer != nil,
              let first = rows.firstIndex(where: { trackDragOrigins[$0.id] != nil }),
              let group = rows.first(where: { $0.id == .init(track: parent) }),
              let color = group.color else { return nil }
        let colors = Array((group.ancestorColors + [color]).prefix(3))
        let moving = rows[first...].prefix { trackDragOrigins[$0.id] != nil }
        return .init(id: .init(parent: parent, row: first), colors: colors, height: CGFloat(moving.count) * rowHeight)
    }

    private func timelineGutters(_ colors: [SoundDeskProject.RGB]) -> some View {
        HStack(spacing: 0) {
            ForEach(Array(colors.enumerated()), id: \.offset) { _, ancestor in
                Rectangle().fill(mixerHeaderTint(ancestor)).frame(width: 7)
                Rectangle().fill(trackBorder).frame(width: 1)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func timelineDetachedGutterDepth(for row: SoundDeskProject.Row,
                                             destination: TimelineGutterPreview?) -> Int {
        guard let origin = trackDragOrigins[row.id] else { return 0 }
        if trackMovePreview == nil { return min(origin.ancestorCount, 3) }
        return destination?.colors.count ?? 0
    }

    private func timelineTrackHeader(_ row: SoundDeskProject.Row, separatorDepth: Int,
                                     isCollapsed: Bool, destination: TimelineGutterPreview?) -> some View {
        let origin = trackDragOrigins[row.id]
        let detachedDepth = timelineDetachedGutterDepth(for: row, destination: destination)
        return trackHeader(row, separatorDepth: separatorDepth, isCollapsed: isCollapsed,
                           detachedGutterDepth: detachedDepth, floating: origin != nil)
            .overlay(alignment: .trailing) {
                if let drop = trackMovePreview?.drop, drop.entersGroup, let parent = drop.parent,
                   row.id == .init(track: parent) {
                    Rectangle().fill(accent.opacity(0.3))
                        .padding(.leading, CGFloat(min(row.depth, 3)) * 8)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
            .animation(reduceMotion || origin == nil ? nil : .stripSnap, value: detachedDepth)
            .animation(reduceMotion || origin == nil ? nil : .stripSnap, value: row.depth)
    }

    private func timelineDragGutters(in rows: [SoundDeskProject.Row], target: TimelineGutterPreview?) -> some View {
        let original = trackDragPointer == nil ? rows : timelineRows(in: previewTracks, collapsed: collapsedTracks)
        return ZStack(alignment: .topLeading) {
            ForEach(Array(original.enumerated()), id: \.element.id) { index, row in
                if !row.ancestorColors.isEmpty {
                    let origin = trackDragOrigins[row.id]
                    let depth = min(origin?.ancestorCount ?? row.ancestorColors.count, 3)
                    let closes = origin != nil && trackMovePreview != nil
                    timelineGutters(Array(row.ancestorColors.prefix(depth)))
                        .frame(height: rowHeight)
                        .scaleEffect(x: 1, y: closes ? 0 : 1, anchor: .top)
                        .animation(reduceMotion ? nil : .stripSnap, value: closes)
                        .offset(y: CGFloat(index) * rowHeight)
                        .opacity(origin == nil ? 0 : 1)
                }
            }
            if let target {
                let y = CGFloat(target.id.row) * rowHeight
                timelineGutters(target.colors)
                    .frame(height: target.height)
                    .alignmentGuide(.top) { _ in -y }
                    .id(target.id)
                    .transition(HierarchyGutterTransition(axis: .vertical))
            }
        }
        .animation(reduceMotion ? nil : .stripSnap, value: target?.id)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

#if WORKFLOW_EVIDENCE || (os(iOS) && targetEnvironment(simulator))
    private func workflowGroupGutter(_ stage: TimelineGroupGutterStage) throws {
        clearTrackDrag()
        let audio = previewTracks.filter { $0.kind == "audio" }
        guard audio.count >= 3 else { throw CocoaError(.fileReadCorruptFile) }
        if stage == .prepare {
            switchWorkspace(.timeline)
            verticalScrollPosition.scrollTo(y: 0)
            scrollPosition.scrollTo(x: 0)
            groupTracks([.init(track: audio[0].id), .init(track: audio[1].id)])
            return
        }
        guard let group = audio[0].groupId else { throw CocoaError(.fileReadCorruptFile) }
        if stage == .finish {
            ungroupTracks([.init(track: group)])
            return
        }
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        let overGroup = stage == .enter || stage == .outside
        let intoGroup = stage == .enter
        let source = overGroup ? audio[2].id : audio[0].id
        let target = overGroup ? group : stage == .hold ? source : audio[2].id
        guard let sourceRow = rows.firstIndex(where: { $0.id == .init(track: source) }),
              let targetRow = rows.firstIndex(where: { $0.id == .init(track: target) }) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        func center(_ index: Int) -> CGFloat {
            laneTop + (CGFloat(index) + 0.5) * rowHeight - verticalOffset
        }
        selectedTracks = [rows[sourceRow].id]
        let grabOffset = rowHeight * 0.38
        beginTrackDrag(rows[sourceRow], at: CGPoint(x: 90, y: center(sourceRow) + grabOffset))
        let groupOffset = overGroup ? rowHeight * (intoGroup ? 0.1 : -0.1) : stage == .hold ? rowHeight * 0.25 : 0
        let point = CGPoint(x: stage == .leave ? 4 : 90, y: center(targetRow) + grabOffset + groupOffset)
        if stage == .leave {
            let above = CGPoint(x: point.x, y: point.y - rowHeight * 0.1)
            let below = CGPoint(x: point.x, y: point.y + rowHeight * 0.1)
            guard let before = previewTrackMove(at: above), let after = previewTrackMove(at: below),
                  let neighbor = previewTracks.firstIndex(where: { $0.id == audio[2].id }),
                  before.drop.boundary == neighbor, after.drop.boundary == neighbor + 1 else {
                throw AudioPreferences.Error(message: "Timeline insertion did not follow the dragged row midpoint.")
            }
        }
        trackDragPointer = point
        updateTrackMovePreview(at: point)
        if stage == .hold {
            guard trackMovePreview == nil, timelineDetachedGutterDepth(for: rows[sourceRow], destination: nil) == 1 else {
                throw AudioPreferences.Error(message: "The held track did not leave its ancestor gutter at the source slot.")
            }
            return
        }
        guard let preview = trackMovePreview, preview.drop.parent == (intoGroup ? group : nil),
              let moved = preview.tracks.first(where: { $0.id == source }),
              moved.groupId == preview.drop.parent else {
            throw AudioPreferences.Error(message: "Timeline group drag did not preview the expected parent.")
        }
        if intoGroup {
            guard let groupIndex = preview.tracks.firstIndex(where: { $0.id == group }),
                  preview.tracks.indices.contains(groupIndex + 1),
                  preview.tracks[groupIndex + 1].id == source else {
                throw AudioPreferences.Error(message: "Timeline did not place the gap before the first child.")
            }
        } else if stage == .outside {
            guard previewTracks.indices.contains(preview.drop.boundary),
                  previewTracks[preview.drop.boundary].id == group else {
                throw AudioPreferences.Error(message: "Timeline did not place the gap before the group.")
            }
        }
    }
#endif

    private func trackDragDelta(at pointer: CGPoint) -> CGFloat {
        pointer.y - laneTop + verticalOffset - trackDragAnchor.pointer
    }

    private struct TrackRowPosition: ViewModifier {
        let y: CGFloat
        let dragging: Bool
        let animation: Animation?

        func body(content: Content) -> some View {
            content.offset(y: y)
                .animation(animation, value: y)
                .zIndex(dragging ? 1 : 0)
        }
    }

    private func previewTrackMove(at pointer: CGPoint) -> TrackMovePreview? {
        guard let selection = trackDragSelection, (0..<(headerWidth + gutter)).contains(pointer.x),
              (laneTop..<max(laneTop, scrollingTrackBottom)).contains(pointer.y) else { return nil }
        // Hit test the original order so a moving row cannot retarget itself.
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        let delta = trackDragDelta(at: pointer)
        let center = trackDragAnchor.center + delta
        let centerIndex = Int(max(0, center) / rowHeight)
        let centerFraction = center / rowHeight - CGFloat(centerIndex)
        let indices = Dictionary(uniqueKeysWithValues: previewTracks.enumerated().map { ($1.id, $0) })
        if workspace == .timeline {
            return timelineTrackMove(rows: rows, indices: indices, selection: selection,
                                     center: center, pointerX: pointer.x, forward: delta >= 0)
        }
        let anchor = center + (delta < 0 ? -rowHeight / 2 : rowHeight / 2)
        let y = max(0, anchor)
        let rowIndex = Int(y / rowHeight)
        let drop: TrackDrop
        if rows.indices.contains(centerIndex), (0.25...0.75).contains(centerFraction),
           let index = indices[rows[centerIndex].id.track], previewTracks[index].kind == "group" {
            drop = TrackDrop(boundary: SoundDeskProject.Track.subtreeEnd(at: index, in: previewTracks),
                             parent: previewTracks[index].id, entersGroup: true)
        } else if rowIndex >= rows.count {
            drop = TrackDrop(boundary: previewTracks.count, parent: nil, entersGroup: false)
        } else {
            let row = rows[rowIndex]
            guard var index = indices[row.id.track] else { return nil }
            let offset = y - CGFloat(rowIndex) * rowHeight
            var depth = row.depth - (row.id.subtrack == nil ? 0 : 1)
            let desiredDepth = Int((max(0, pointer.x - 34) / 8).rounded())
            while depth > desiredDepth, let parent = previewTracks[index].groupId,
                  let ancestor = indices[parent] {
                index = ancestor
                depth -= 1
            }
            let after = row.id.subtrack != nil || offset > rowHeight / 2
                || (offset == rowHeight / 2 && delta >= 0)
            let boundary = after ? SoundDeskProject.Track.subtreeEnd(at: index, in: previewTracks) : index
            drop = TrackDrop(boundary: boundary, parent: previewTracks[index].groupId, entersGroup: false)
        }
        guard let tracks = SoundDeskProject.Track.moving(
            selection, to: drop.boundary, parent: drop.parent, in: previewTracks
        ), let index = tracks.firstIndex(where: { selection.contains($0.id) }) else { return nil }
        return TrackMovePreview(drop: drop, tracks: tracks, snap: TrackSnap(index: index, parent: drop.parent))
    }

    private func timelineTrackMove(rows: [SoundDeskProject.Row], indices: [UUID: Int], selection: Set<UUID>,
                                   center: CGFloat, pointerX: CGFloat, forward: Bool) -> TrackMovePreview? {
        let pressed = Int(max(0, trackDragAnchor.center) / rowHeight)
        guard rows.indices.contains(pressed),
              let order = MixerTrackOrder(at: pressed, in: rows,
                                          selected: Set(selection.map { .init(track: $0) })) else { return nil }
        let target = order.remainingRows.firstIndex {
            let midpoint = (CGFloat($0) + 0.5) * rowHeight
            return center < midpoint || (center == midpoint && !forward)
        } ?? order.remainingRows.count
        let cross = max(0, pointerX - 16)
        let result = order.resolveProjectDrop(in: rows, tracks: previewTracks, trackIndices: indices,
                                              target: target, position: center, rowExtent: rowHeight,
                                              desiredDepth: Int(cross / 8), forward: forward,
                                              groupCenter: 0.5...0.75, insertsAtGroupStart: true) { depth, _ in
            let leading = 16 + CGFloat(min(depth, 3)) * 8
            return (leading..<headerWidth).contains(pointerX)
        }
        guard let move = result.drop else { return nil }
        let boundary = move.before.flatMap { indices[$0] } ?? previewTracks.count
        let drop = TrackDrop(boundary: boundary, parent: move.parent, entersGroup: move.entersGroup)
        guard let tracks = SoundDeskProject.Track.moving(selection, to: boundary, parent: move.parent, in: previewTracks),
              let index = tracks.firstIndex(where: { selection.contains($0.id) }) else { return nil }
        return .init(drop: drop, tracks: tracks, snap: .init(index: index, parent: move.parent))
    }

    private func updateTrackMovePreview(at pointer: CGPoint) {
        let preview = previewTrackMove(at: pointer)
        trackSnapFeedback.update(preview?.snap)
        trackMovePreview = preview
    }

    private func trackDropGuide(in rows: [SoundDeskProject.Row]) -> CGRect? {
        guard let trackMovePreview, let trackDragSelection else { return nil }
        let drop = trackMovePreview.drop
        let index = rows.firstIndex { row in
            guard row.id.subtrack == nil else { return false }
            return drop.entersGroup ? row.id.track == drop.parent : trackDragSelection.contains(row.id.track)
        }
        guard let index else { return nil }
        let left = CGFloat(min(rows[index].depth, 3)) * 8
        let y = CGFloat(index) * rowHeight
        return CGRect(x: left, y: drop.entersGroup ? y : y - 1,
                      width: headerWidth - left, height: drop.entersGroup ? rowHeight : 2)
    }

    private func cancelTrackDrag() {
        if trackDragSelection != nil { cancelledTrackDrag = true }
        clearTrackDrag()
    }

    private func clearTrackDrag() {
        trackSnapFeedback.reset()
        trackDragSelection = nil
        trackDragOrigins.removeAll()
        trackDragPointer = nil
        trackMovePreview = nil
    }

    private func scrollDuringLaneDrag() {
        let pointer: CGPoint
        if let trackDragPointer, (0..<(headerWidth + gutter)).contains(trackDragPointer.x) {
            pointer = trackDragPointer
        } else if workspace != .mixer, let position = installedEffectDrag?.pointer.position {
            let local = CGPoint(x: position.x - timelineFrame.minX, y: position.y - timelineFrame.minY)
            let width = workspace == .instrument ? headerWidth : timelineFrame.width
            guard (0..<width).contains(local.x) else { return }
            pointer = local
        } else if workspace == .timeline, let drag = clipDrag, case .move = drag.mode,
                  timelineDropRowIndex(at: drag.location) != nil {
            pointer = drag.location
        } else if workspace == .timeline, let drag = catalogDrag,
                  drag.kind.placesClips,
                  timelineDropRowIndex(at: drag.point) != nil {
            pointer = drag.point
        } else {
            return
        }
        let bottom = scrollingTrackBottom
        guard (laneTop..<bottom).contains(pointer.y) else { return }
        let edge: CGFloat = 24
        let delta = max(0, pointer.y - (bottom - edge)) - max(0, laneTop + edge - pointer.y)
        let next = max(0, min(verticalScrollLimit, verticalOffset + delta * 0.5))
        if delta != 0, next != verticalOffset { verticalScrollPosition.scrollTo(y: next) }
    }

    private func addTrack(kind: String, parent: UUID? = nil) {
        guard canEditTracks else { return }
        if let parent {
            requestTrackEdit(.init(operation: .addChild, trackId: parent, kind: kind),
                             expand: parent)
        } else {
            requestTrackEdit(.init(operation: .add, kind: kind))
        }
    }

    private func addBeatSubtrack(to index: Int) {
        guard canEditTracks, previewTracks[index].kind == "beat" else { return }
        requestTrackEdit(.init(operation: .addSubtrack, trackId: previewTracks[index].id))
    }

    private func duplicateTrack() {
        guard canEditTracks else { return }
        let tracks = selectedTracks.filter { $0.subtrack == nil }.map(\.track)
        if !tracks.isEmpty {
            requestTrackEdit(.init(operation: .duplicate, selection: tracks))
        } else if let parent = selectedTracks.first?.track, selectedTracks.allSatisfy({ $0.track == parent }) {
            requestTrackEdit(.init(operation: .duplicateSubtracks, selection: selectedTracks.compactMap(\.subtrack),
                                   trackId: parent))
        }
    }

    private var rulerStep: UInt64 {
        let frames = (Double(currentProject.sampleRateHz) * currentProject.clock.initialBeatSeconds).rounded(.down)
        return frames >= Double(UInt64.max) ? UInt64.max : max(1, UInt64(frames))
    }

    private func seekPlacement(at x: CGFloat, scale: Double) -> (frame: UInt64, target: UInt64?) {
        let frames = (x + horizontalOffset) * Double(currentProject.sampleRateHz) / scale
        return currentProject.clock.framePlacement(frames, within: 0...lastSeekFrame, scale: scale, snap: !shiftHeld)
    }

    private func seekFromRuler(at x: CGFloat, scale: Double) {
        let placement = seekPlacement(at: x, scale: scale)
        rulerSnapFeedback.update(placement.target)
        rulerSnapFeedback.reset()
        seek(to: placement.frame)
    }

    private func seek(to frame: UInt64) {
        guard !recordingBusy else { return }
        if !playing { playbackReadings.frame = frame }
        if !audioUnavailable { submitAudio(playback.seek(frame)) }
    }

    private func ruler(scale: Double, viewport: CGFloat) -> some View {
        Color.clear
            .frame(width: viewport, height: rulerHeight - loopBandHeight)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .updating($rulerPointer) { value, pointer, _ in
                    pointer = value.location.x
                }
                .onChanged { rulerSnapFeedback.update(seekPlacement(at: $0.location.x, scale: scale).target) }
                .onEnded { seekFromRuler(at: $0.location.x, scale: scale) })
            .allowsHitTesting(!recordingBusy)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Timeline ruler")
            .accessibilityValue(timecode)
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment:
                    let limit = max(playhead, lastSeekFrame)
                    seek(to: playhead + min(rulerStep, limit - playhead))
                case .decrement:
                    seek(to: playhead - min(playhead, rulerStep))
                @unknown default: break
                }
            }
    }

    private func playheadMarker(grid: TimelineGrid) -> some View {
        let x = currentProject.seconds(playhead) * grid.scale - grid.offset
        let markerWidth: CGFloat = 10
        return ZStack(alignment: .topLeading) {
            Color.clear
            if (0..<grid.viewport).contains(x) {
                VStack(spacing: 0) {
                    Image(systemName: "triangle.fill")
                        .font(.system(size: 9))
                        .rotationEffect(.degrees(180))
                        .foregroundStyle(accent)
                    Rectangle()
                        .fill(accent.opacity(0.85))
                        .frame(width: 1)
                }
                .frame(width: markerWidth)
                .offset(x: x + 0.5 - markerWidth / 2)
            }
        }
        .frame(width: grid.viewport)
        .clipped()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func color(_ rgb: SoundDeskProject.RGB?) -> Color {
        guard let rgb else { return accent }
        return Color(red: Double(rgb.r) / 255, green: Double(rgb.g) / 255, blue: Double(rgb.b) / 255)
    }

    private func trackHeader(_ track: SoundDeskProject.Row, separatorDepth: Int, isCollapsed: Bool,
                             inReturnBank: Bool = false, detachedGutterDepth: Int = 0,
                             floating: Bool = false) -> some View {
        let ancestors = Array(track.ancestorColors.dropFirst(detachedGutterDepth).prefix(3 - detachedGutterDepth))
        let inset = CGFloat(detachedGutterDepth) * 8
        return HStack(spacing: meterSpacing) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    if track.canExpand {
                        disclosure(track, collapsed: isCollapsed)
                    }
                    trackName(track, inReturnBank: inReturnBank)

                    if trackSize < 2 {
                        trackControls(track)
                            .stripDragControl(inReturnBank)
                            .disabled(trackEditBlocksControls || historyPending)
                            .allowsHitTesting(pendingTrackMove == nil && !historyPending)
                    }
                }
                if trackSize >= 2 {
                    HStack(spacing: 0) {
                        trackControls(track)
                            .stripDragControl(inReturnBank)
                            .disabled(trackEditBlocksControls || historyPending)
                            .allowsHitTesting(pendingTrackMove == nil && !historyPending)
                        Spacer(minLength: 0)
                        HStack(spacing: 4) {
                            TrackKnob(kind: .pan, trackName: track.name, accent: accent,
                                              railColor: levelRailColor, value: Binding(
                                get: { trackPan[track.id] ?? track.mix.pan ?? 0 },
                                set: { trackPan[track.id] = $0 }
                            )) { submitAudio(playback.mix(track.id, TimelineAudioPan, $0)) }
                            TrackKnob(kind: .gain, trackName: track.name, accent: accent,
                                              railColor: levelRailColor, value: Binding(
                                get: { trackGain[track.id] ?? track.mix.gainDb ?? 0 },
                                set: { trackGain[track.id] = $0 }
                            )) { submitAudio(playback.mix(track.id, TimelineAudioGain, $0)) }
                        }
                        .stripDragControl(inReturnBank)
                        .allowsHitTesting(pendingTrackMove == nil && !historyPending)
                    }
                }
            }
            let meterID = track.id.subtrack ?? track.id.track
            SoundDeskLiveView {
                stereoMeter(rowHeight: rowHeight, trackName: track.name,
                            levels: playbackReadings.tracks[meterID] ?? .init(), meterID: meterID)
            }
        }
        .padding(.leading, 22 + CGFloat(ancestors.count) * 8)
        .padding(.trailing, meterInset)
        .frame(width: headerWidth - inset, height: rowHeight, alignment: .leading)
        .dropDestination(for: URL.self, isEnabled: track.id.subtrack != nil && canEditTimeline) { urls, _ in
            if let subtrack = track.id.subtrack, urls.count == 1, let url = urls.first, FinderDrop.supports(url) {
                loadBeatSample(subtrack, url, nil)
            }
        }
        .background {
            Rectangle()
                .fill((installedEffectTarget ?? catalogUnitTarget)?.row == track.id
                      || (finderHover?.beatSample ?? beatSampleTarget).map { $0 == track.id.subtrack } == true ? accent.opacity(0.25)
                    : selectedTracks.contains(track.id) ? selectedTrackHeaderFill : .clear)
                .contentShape(Rectangle())
                .onTapGesture {
                    selectTrackFromPanel(track.id)
                }
                .gesture(trackDragGesture(from: track), isEnabled: !inReturnBank && track.id.subtrack == nil)
        }
        .background(trackDragOrigins[track.id] == nil ? Color.clear : trackBackground)
        .overlay(alignment: .leading) {
            HStack(spacing: 0) {
                timelineGutters(ancestors)
                TrackColorStrip(color: mixerHeaderTint(track.color))
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .overlay(alignment: .bottom) {
            Rectangle().fill(trackBorder)
                .frame(height: 1)
                .padding(.leading, max(0, CGFloat(min(separatorDepth, 3)) * 8 - inset))
                .allowsHitTesting(false)
        }
        .contentShape(Rectangle())
        .contextMenu {
            if trackRename?.matches(track.id, in: .trackHeader) != true { trackContextMenu(track) }
        }
        .shadow(color: .black.opacity(floating ? 0.24 : 0), radius: 5)
        .padding(.leading, inset)
    }

    private func activateTrackName(_ track: SoundDeskProject.Row, inMixer: Bool = false) {
#if os(macOS)
        if inputGeometry.trackClicks.isDoubleClick(on: .header(track.id), event: SoundDeskInput.event) {
            beginRename(track)
            return
        }
#endif
        selectTrackFromPanel(track.id, mixer: inMixer)
    }

    @ViewBuilder
    private func trackName(_ track: SoundDeskProject.Row, inMixer: Bool = false, inReturnBank: Bool = false) -> some View {
        let icon = Image(systemName: track.icon)
            .font(inMixer ? .system(size: 11, weight: .medium) : nil)
            .foregroundStyle(inMixer ? .primary : .secondary).frame(width: inMixer ? 14 : 18)
        let label = HStack(spacing: inMixer ? 4 : 9) {
            icon
            Text(track.name)
                .font(.system(size: inMixer ? 11 : 13, weight: inMixer ? .semibold : .medium))
                .foregroundStyle(palette?.color("text") ?? .primary)
                .lineLimit(1)
#if WORKFLOW_EVIDENCE
                .background { workflowTrackNameProbe(track.id, inMixer: inMixer) }
#endif
        }
        .frame(maxWidth: .infinity, alignment: inMixer ? .center : .leading)
        .contentShape(Rectangle())
        if let edit = trackRename, edit.matches(track.id, in: .trackHeader) {
            HStack(spacing: inMixer ? 4 : 9) {
                icon
                TrackNameEditor(edit: edit, fontSize: inMixer ? 11 : 13) { id, name in
                    finishTrackRename(name, expected: id)
                }
                .stripDragControl(inMixer || inReturnBank)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        } else if track.id.subtrack != nil && !inMixer {
            label
#if os(macOS)
                .onTapGesture { activateTrackName(track) }
#else
                .trackNameTaps(select: { selectTrackFromPanel(track.id) }, rename: { beginRename(track) })
#endif
                .focusable(workspace != .timeline)
                .focusEffectDisabled()
                .focused($trackPanelFocus, equals: track.id)
#if os(iOS)
                .onUnitArrowPress { navigateTracks(from: track.id, forward: $0) }
#endif
                .accessibilityAddTraits(.isButton)
                .accessibilityAddTraits(selectedTracks.contains(track.id) ? .isSelected : [])
                .accessibilityAction { selectTrackFromPanel(track.id) }
                .accessibilityAction(named: "Rename") { beginRename(track) }
        } else {
            Button {
                activateTrackName(track, inMixer: inMixer)
            } label: { label }
            .buttonStyle(.plain)
            .focusable(workspace != .timeline)
            .focusEffectDisabled()
            .focused($trackPanelFocus, equals: track.id)
#if os(iOS)
            .onUnitArrowPress { navigateTracks(from: track.id, forward: $0) }
#endif
            .accessibilityAddTraits(selectedTracks.contains(track.id) ? .isSelected : [])
#if os(iOS)
            .simultaneousGesture(TapGesture(count: 2).onEnded { beginRename(track) })
#endif
            .highPriorityGesture(trackDragGesture(from: track), isEnabled: !inMixer && !inReturnBank && track.id.subtrack == nil)
        }
    }

    private func stereoMeter(rowHeight: CGFloat, trackName: String, levels: SoundDeskPlayback.Levels,
                             meterID: UUID? = nil) -> some View {
        TrackHeaderMeter(name: trackName, levels: levels, height: max(22, rowHeight - 2 * meterInset), rail: levelRailColor) {
            submitAudio(playback.resetMeter(for: meterID))
        }
    }

    private func disclosure(_ track: SoundDeskProject.Row, collapsed: Bool) -> some View {
        let action = collapsed ? "Expand" : "Collapse"
        return Button {
            guard canEditTracks else { return }
            requestTrackEdit(.init(operation: .collapse, trackId: track.id.track, collapsed: !collapsed),
                             collapseSelection: collapsed ? nil : track.id)
        } label: {
            Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                .font(.system(size: 9, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: 16, height: 22)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(action)
        .accessibilityLabel("\(action) \(track.name)")
    }

    private func trackControls(_ track: SoundDeskProject.Row, adjustsMix: Bool = true) -> some View {
        HStack(spacing: 8) {
            MixTogglePair(
                label: "Mute and Solo",
                leading: trackToggle("M", action: "Mute", track: track, members: $mutedTracks,
                            fill: SoundDeskAccent.blueGrey.color.opacity(0.28), isSegment: true) {
                    submitAudio(playback.mix(track.id, TimelineAudioMute, $0 ? 1 : 0))
                },
                trailing: trackToggle("S", action: "Solo", track: track, members: $soloedTracks,
                                      fill: MixToggle.soloFill, isSegment: true) {
                    submitAudio(playback.mix(track.id, TimelineAudioSolo, $0 ? 1 : 0))
                }
            )
            .disabled(!adjustsMix || recordingBusy)
            if track.canArm {
                SoundDeskLiveView {
                    let midiTarget = track.icon == "pianokeys" && midiTargets.contains(track.id.track)
                    MixTogglePair(
                        label: "Record Arm and Input Monitoring",
                        leading: recordArm(track, midiTarget: midiTarget),
                        trailing: monitorToggle(track, midiTarget: midiTarget)
                    )
                }
            }
        }
    }

    private func recordArm(_ track: SoundDeskProject.Row, midiTarget: Bool) -> MixToggle {
        let explicit = armedTracks.contains(track.id)
        let selected = recordingSelection == track.id.track
        let fallback = if track.icon == "waveform" {
            recordingBusy ? frozenAudioTracks.contains(track.id.track) : audioRecordingTargets.contains(track.id.track)
        } else {
            selected && midiTarget
        }
        let peak = playbackReadings.recording.inputPeaks[track.id.track]
        let tooltip = peak.map { value in
            let db = value > 0 ? String(format: "%.1f dBFS", 20 * log10(value)) : "−∞ dBFS"
            return "Record Arm · Input \(db)"
        }
        return MixToggle(
            symbol: "R", label: "Record Arm \(track.name)", tooltip: tooltip,
            isOn: Binding(get: { explicit }, set: { armed in
                guard !recordingBusy else { return }
                if armed { armedTracks.insert(track.id) } else { armedTracks.remove(track.id) }
            }),
            fill: AudioRecording.tint.opacity(0.28), isSegment: true,
            foreground: explicit || fallback ? AudioRecording.tint : nil, enabled: !recordingBusy
        )
    }

    private func monitorToggle(_ track: SoundDeskProject.Row, midiTarget: Bool) -> MixToggle {
        let midi = track.icon == "pianokeys"
        let enabled: Bool
        if midi {
            let mode = track.midiMonitor ?? catalogLibrary.midiOptionsDefaults?.monitor
            enabled = mode == .on || (mode == .auto && midiTarget)
        } else {
            enabled = inputMonitors.contains(track.id.track)
        }
        let label = enabled ? "Disable input monitoring" : "Enable input monitoring"
        return MixToggle(
            symbol: "I", label: "Input Monitoring \(track.name)", tooltip: label,
            isOn: Binding(get: { enabled }, set: { monitor in
                if midi {
                    setMIDIMonitor(track.id.track, mode: monitor ? .on : .off)
                } else {
                    setInputMonitor(track.id.track, enabled: monitor)
                }
            }),
            fill: accent.opacity(0.28), isSegment: true,
            foreground: enabled ? accent : nil,
            enabled: !midi || (canEditTracks && catalogLibrary.midiOptionsDefaults != nil)
        )
    }

    private func setInputMonitor(_ track: UUID, enabled: Bool) {
        if enabled {
            inputMonitors.insert(track)
            if !usesInputMonitoringFixture, AVCaptureDevice.authorizationStatus(for: .audio) == .denied {
                playbackError = "Allow SoundDesk to use the microphone in system settings."
            }
        } else {
            inputMonitors.remove(track)
        }
    }

    private func trackToggle(
        _ symbol: String, action: String, track: SoundDeskProject.Row,
        members: Binding<Set<SoundDeskProject.Row.ID>>, fill: Color,
        isSegment: Bool = false,
        onToggle: ((Bool) -> Void)? = nil
    ) -> MixToggle {
        MixToggle(symbol: symbol, label: "\(action) \(track.name)", tooltip: action, isOn: Binding(
            get: { members.wrappedValue.contains(track.id) },
            set: { enabled in
                guard pendingTrackMove == nil else { return }
                if enabled {
                    members.wrappedValue.insert(track.id)
                } else {
                    members.wrappedValue.remove(track.id)
                }
                onToggle?(enabled)
            }
        ), fill: fill, isSegment: isSegment)
    }

    private struct ClipDrag {
        enum Mode {
            case move
            case edge(left: Bool, kind: TimelineClipPlacement.Edge.Kind)
        }

        struct Source {
            let trackIndex: Int
            let clip: SoundDeskProject.Clip
            let copyID: UUID
        }

        let sources: [Source]
        let mode: Mode
        let origin: CGPoint
        let initialOffset: CGFloat
        let addedTrackIDs: [UUID]
        let edgeBounds: ClosedRange<UInt64>?
        var location: CGPoint
    }

    private struct SamplerClipDrag {
        let clip: UUID
        let row: SoundDeskProject.Row.ID
        let layer: UUID
        var point: CGPoint
    }

    private var laneTop: CGFloat {
        rulerHeight + 1 + (workspace != .instrument ? arrangementHeight : 0)
    }

    private func clipGesture(track: SoundDeskProject.Row?, layout: TimelineMarqueeDrag.Layout) -> some Gesture {
        DragGesture(minimumDistance: 4, coordinateSpace: .named(Self.timelineCoordinates))
            .updating($draggingClip) { _, dragging, _ in dragging = true }
            .onChanged { drag in
                guard !recordingBusy, audioReady, !historyPending, pendingClipEdit == nil, pendingTimingEdit == nil, pendingTrackMove == nil,
                      trackDragSelection == nil, !cancelledClipDrag, !arrangementDragging, catalogDrag == nil else { return }
                if clipDrag == nil, selectionDrag == nil {
                    let modifiers = SoundDeskInput.event?.modifierFlags ?? SoundDeskEvent.modifierFlags
                    selectionDrag = selectionStart(at: drag.startLocation, track: track, modifiers: modifiers, layout: layout)
                }
                if let selectionDrag {
                    selectionDrag.pointer = drag.location
                    updateSelectionDrag()
                    return
                }
                if clipDrag == nil, let track {
                    let origin = lanePoint(drag.startLocation)
                    guard track.id.subtrack == nil, let row = layout.rows.firstIndex(where: { $0.id == track.id }),
                          let (clip, mode) = clipHit(in: track, x: origin.x, y: origin.y - CGFloat(row) * rowHeight,
                                                    scale: layout.scale)
                    else { return }
                    beginClipDrag(track: track, clip: clip, mode: mode, origin: drag.startLocation)
                }
                updateClipDrag(at: drag.location)
            }
            .onEnded { drag in
                if let selectionDrag {
                    selectionDrag.pointer = drag.location
                    updateSelectionDrag()
                    finishSelectionDrag()
                    return
                }
                finishClipDrag(at: drag.location)
            }
    }

    private func updateClipDrag(at location: CGPoint) {
        clipDrag?.location = location
#if os(iOS)
        let point = CGPoint(x: timelineFrame.minX + location.x, y: timelineFrame.minY + location.y)
        if appearsActive,
           openSamplerForClipDrag(at: point, overInstrumentButton: instrumentTabDropArea.contains(point)) { return }
#endif
        beatSampleTarget = beatSampleDrop(at: location)
        updateClipPreview(free: shiftHeld, copy: optionHeld)
    }

    private func finishClipDrag(at location: CGPoint) {
        guard let drag = clipDrag, !cancelledClipDrag else {
            clearClipPreview()
            return
        }
        if let target = beatSampleDrop(at: location), let clip = drag.sources.first?.clip.id {
            loadBeatSample(target, nil, clip)
            clearClipPreview()
            return
        }
        clipDrag?.location = location
        let event = SoundDeskInput.event
        let flags = event?.type == .leftMouseUp ? event?.modifierFlags : nil
        let modifiers = flags ?? SoundDeskEvent.modifierFlags
        updateClipPreview(free: modifiers.contains(.shift), copy: modifiers.contains(.option))
        releaseClipPlacement()
    }

    private func openSamplerForClipDrag(at point: CGPoint, overInstrumentButton: Bool) -> Bool {
        guard overInstrumentButton, !timelineFrame.contains(point),
              let drag = clipDrag, case .move = drag.mode, drag.sources.count == 1,
              let clip = drag.sources.first?.clip else { return false }
        return beginSamplerClipDrag(clip, at: point)
    }

    private func beginSamplerClipDrag(_ clip: SoundDeskProject.Clip, at point: CGPoint) -> Bool {
        guard workspace == .timeline, !documentExclusive,
              catalogAssets.contains(where: { $0.id == clip.assetId && $0.catalogType == "Audio" }),
              let (row, layer) = firstSamplerDropTarget() else { return false }
        switchWorkspace(.instrument)
        samplerClipDrag = .init(clip: clip.id, row: row, layer: layer, point: point)
        samplerDropFrame = .null
        selectedTracks = [row]
        recordingTrack = row
        if row.subtrack != nil { collapsedTracks.remove(row.track) }
        instrumentPage = .layer(layer)
        if appearsActive { SoundDeskCursor.operationNotAllowed.set() }
        return true
    }

    private func firstSamplerDropTarget() -> (SoundDeskProject.Row.ID, UUID)? {
        func samplerLayer(_ instrument: SoundDeskProject.Instrument?) -> UUID? {
            instrument?.layers?.first { $0.state["sampler"]?.object != nil }?.id
        }
        for track in previewTracks {
            if track.kind == "midi", let layer = samplerLayer(track.instrument) {
                return (.init(track: track.id), layer)
            }
            for subtrack in track.beat?.subtracks ?? [] {
                if let layer = samplerLayer(subtrack.instrument) {
                    return (.init(track: track.id, subtrack: subtrack.id), layer)
                }
            }
        }
        return nil
    }

    // The Timeline gesture view is removed when Instrument opens. Finish the same
    // mouse drag through the window monitor that remains attached to the workspace.
    private func routeSamplerClipDrag(_ location: CGPoint, event: SoundDeskEvent, ended: Bool) -> Bool {
        let point = CGPoint(x: clipDropRootFrame.minX + location.x, y: clipDropRootFrame.minY + location.y)
        guard samplerClipDrag != nil else {
#if os(macOS)
            return !ended && appearsActive && openSamplerForClipDrag(at: point,
                overInstrumentButton: instrumentTabDropArea.contains(event))
#else
            return false
#endif
        }
        if appearsActive {
            updateSamplerClipDrag(at: point, ended: ended)
        } else {
            cancelSamplerClipDrag()
        }
        return true
    }

#if WORKFLOW_EVIDENCE
    private func previewSamplerFixtureMove(_ clipID: UUID) {
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        guard let index = rows.firstIndex(where: { $0.clips.contains { $0.id == clipID } }),
              let clip = rows[index].clips.first(where: { $0.id == clipID }),
              let probe = instrumentTabDropArea.view, let window = probe.window else {
            preconditionFailure("The audio clip and Instrument button must be visible in the drag fixture.")
        }
        let origin = CGPoint(x: headerWidth + gutter + currentProject.seconds(clip.startFrame) * timelineScale
                                - horizontalOffset + 30,
                             y: laneTop + (CGFloat(index) + 0.5) * rowHeight - verticalOffset)
        let next = CGPoint(x: origin.x + 45, y: origin.y)
        let point = CGPoint(x: timelineFrame.minX + next.x, y: timelineFrame.minY + next.y)
        let content = window.contentLayoutRect
        let event = samplerFixtureEvent(in: window, at: CGPoint(x: content.midX, y: content.midY))
        beginClipDrag(track: rows[index], clip: clip, mode: .move, origin: origin)
        let hit = instrumentTabDropArea.contains(event)
        precondition(!hit, "The Instrument button must exclude the arrangement. "
                     + "Probe bounds: \(probe.bounds), visible: \(probe.visibleRect), "
                     + "event: \(event.locationInWindow), local event: \(probe.convert(event.locationInWindow, from: nil)).")
        precondition(!openSamplerForClipDrag(at: point, overInstrumentButton: true) && workspace == .timeline,
                     "A point inside the arrangement must stay in Timeline.")
        clipDrag?.location = next
        updateClipPreview(free: true, copy: false)
        precondition(clipRequest != nil && clipPreview?.isEmpty == false,
                     "The audio clip drag must produce a move preview.")
    }

    private func handoffSamplerFixtureMove() {
        guard let probe = instrumentTabDropArea.view, let window = probe.window else {
            preconditionFailure("The Instrument button must be visible in the drag fixture.")
        }
        let center = probe.convert(CGPoint(x: probe.bounds.midX, y: probe.bounds.midY), to: nil)
        let event = samplerFixtureEvent(in: window, at: center)
        let outsideTimeline = CGPoint(x: timelineFrame.minX, y: timelineFrame.minY - 1)
        let hit = instrumentTabDropArea.contains(event)
        precondition(hit, "The Instrument button must hit-test at its center: \(probe.bounds), \(probe.visibleRect).")
        let outside = probe.convert(CGPoint(x: probe.bounds.maxX + 10, y: probe.bounds.midY), to: nil)
        precondition(!instrumentTabDropArea.contains(samplerFixtureEvent(in: window, at: outside)),
                     "The Instrument button must exclude adjacent controls.")
        precondition(openSamplerForClipDrag(at: outsideTimeline, overInstrumentButton: hit) && workspace == .instrument,
                     "Dragging over the Instrument button must hand off to Sampler.")
    }

    private func samplerFixtureEvent(in window: NSWindow, at point: CGPoint) -> NSEvent {
        guard let event = NSEvent.mouseEvent(with: .leftMouseDragged, location: point, modifierFlags: [],
                                             timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                             eventNumber: 0, clickCount: 1, pressure: 1) else {
            preconditionFailure("Could not create the clip-drag event.")
        }
        return event
    }
#endif

    private func updateSamplerClipDrag(at point: CGPoint, ended: Bool) {
        guard let drag = samplerClipDrag else { return }
        guard workspace == .instrument, canEditTimeline, selectedTracks == [drag.row],
              instrumentPage == .layer(drag.layer) else {
            cancelSamplerClipDrag()
            return
        }
        let overSampler = samplerDropFrame.contains(point)
        if ended {
            cancelSamplerClipDrag()
            if overSampler { loadLayerSample(drag.row.subtrack ?? drag.row.track, drag.layer, nil, drag.clip, false) }
        } else {
            samplerClipDrag?.point = point
            if appearsActive { (overSampler ? SoundDeskCursor.dragCopy : .operationNotAllowed).set() }
        }
    }

    private func cancelSamplerClipDrag() {
        guard samplerClipDrag != nil else { return }
        if appearsActive { SoundDeskCursor.arrow.set() }
        samplerClipDrag = nil
        samplerDropFrame = .null
    }

    private func beatSampleDrop(at point: CGPoint) -> UUID? {
        guard let drag = clipDrag, case .move = drag.mode, drag.sources.count == 1,
              let source = drag.sources.first,
              catalogAssets.contains(where: { $0.id == source.clip.assetId && $0.catalogType == "Audio" }) else { return nil }
        let row = Int(floor(lanePoint(point).y / rowHeight))
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        if point.x >= 0, point.x < headerWidth, point.y >= laneTop,
           point.y < scrollingTrackBottom, rows.indices.contains(row), let subtrack = rows[row].id.subtrack {
            return subtrack
        }
        let global = CGPoint(x: point.x + timelineFrame.minX, y: point.y + timelineFrame.minY)
        return beatEditorDropGeometry.rows.first(where: { $0.value.contains(global) })?.key
    }

    private func lanePoint(_ point: CGPoint) -> CGPoint {
        CGPoint(x: point.x - headerWidth - gutter + horizontalOffset,
                y: point.y - laneTop + verticalOffset)
    }

    private func selectionStart(at point: CGPoint, track: SoundDeskProject.Row?,
                                modifiers: SoundDeskEvent.ModifierFlags, layout: TimelineMarqueeDrag.Layout) -> ClipSelectionDrag? {
        let origin = lanePoint(point)
        let index = Int(floor(origin.y / rowHeight))
        let mode: ClipSelectionDrag.Mode
        if modifiers.contains(.command), let track, track.id.subtrack == nil {
            mode = .timeRange
        } else if let track, track.id.subtrack == nil, let range = timeRange, range.tracks.contains(track.id.track),
                  let anchor = previewTracks.firstIndex(where: { $0.id == track.id.track }),
                  origin.x >= currentProject.seconds(range.start) * layout.scale,
                  origin.x < currentProject.seconds(range.end) * layout.scale,
                  !isClipEdge(in: track, x: origin.x, y: origin.y - CGFloat(index) * rowHeight) {
            mode = .moveRange(range, anchor: anchor, newTrackIDs: previewTracks.map { _ in UUID() })
        } else {
            if let track, track.id.subtrack == nil {
                let y = origin.y - CGFloat(index) * rowHeight
                if clipHit(in: track, x: origin.x, y: y, scale: layout.scale) != nil
                    || track.clips.contains(where: { layout.bounds($0, row: index).contains(origin) }) { return nil }
            }
            guard marqueeInputAvailable else { return nil }
            return startMarquee(at: point, layout: layout, toggle: !modifiers.intersection([.shift, .command]).isEmpty)
        }
        return ClipSelectionDrag(mode: mode, origin: origin, previous: selectedClips,
                                 primary: primaryClipID, pointer: point)
    }

    private func startMarquee(at point: CGPoint, layout: TimelineMarqueeDrag.Layout,
                               toggle: Bool, touch: Bool = false) -> ClipSelectionDrag {
        let previous = currentSelection
        let marquee = TimelineClipMarquee(origin: lanePoint(point), previous: previous, toggles: toggle)
        return ClipSelectionDrag(mode: .marquee(.init(layout: layout, marquee: marquee, highlights: clipHighlights)),
                                 origin: marquee.origin,
                                 previous: previous.ids, primary: previous.primary, pointer: point, touchSelection: touch)
    }

    private func refreshMarquee(_ layout: TimelineMarqueeDrag.Layout) {
        guard case .marquee(let marquee) = selectionDrag?.mode else { return }
        marquee.layout = layout
        updateSelectionDrag()
    }

    private func updateSelectionDrag() {
        guard let drag = selectionDrag else { return }
        let target = lanePoint(drag.pointer)
        switch drag.mode {
        case .marquee(let marquee):
            guard marqueeInputAvailable else {
                cancelSelectionDrag()
                return
            }
            let offset = CGPoint(x: horizontalOffset, y: verticalOffset)
            marquee.update(to: target, offset: offset) { ids in
                // Shift can retain a primary candidate on a hidden track.
                previewTracks.lazy.flatMap(\.clips).first { ids.contains($0.id) }?.id
            }
        case .timeRange:
            let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
            let top = min(drag.origin.y, target.y)
            let bottom = max(drag.origin.y, target.y)
            let scale = timelineScale
            let framesPerPoint = Double(currentProject.sampleRateHz) / scale
            let clock = currentProject.clock
            let anchor = clock.framePlacement(drag.origin.x * framesPerPoint, within: 0...lastSeekFrame,
                                              scale: scale, snap: !shiftHeld)
            let edge = clock.framePlacement(target.x * framesPerPoint, within: 0...lastSeekFrame,
                                            scale: scale, snap: !shiftHeld)
            rangeSnapFeedback.update(edge.target)
            var tracks = rows.enumerated().compactMap { index, row -> UUID? in
                guard row.id.subtrack == nil, CGFloat(index + 1) * rowHeight > top,
                      CGFloat(index) * rowHeight < bottom else { return nil }
                return row.id.track
            }
            let index = Int(floor(drag.origin.y / rowHeight))
            if tracks.isEmpty, rows.indices.contains(index) { tracks = [rows[index].id.track] }
            liveTimeRange = anchor.frame == edge.frame || tracks.isEmpty ? nil : ClipTimeRange(
                tracks: tracks, start: min(anchor.frame, edge.frame), end: max(anchor.frame, edge.frame))
        case .moveRange(let range, let anchor, let newTrackIDs):
            let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
            let indices = range.tracks.compactMap { id in previewTracks.firstIndex { $0.id == id } }
            let placement = rangePlacement(range, from: drag.origin, to: target, pointer: drag.pointer,
                                           anchor: anchor, indices: indices, newTrackIDs: newTrackIDs, rows: rows)
            liveTimeRange = placement?.0
            if !hasClips(in: range) {
                clipRequest = nil
                clipPreview = nil
            } else if clipRequest != placement?.1 {
                clipRequest = placement?.1
                clipPreview = clipRequest.flatMap(playback.preview)?.tracks
            }
        }
    }

    private func finishSelectionDrag() {
        guard let drag = selectionDrag else { return }
        switch drag.mode {
        case .marquee(let marquee):
            restingSelection = marquee.selection
            timeRange = nil
            selectTracksForClips()
        case .timeRange:
            if let liveTimeRange {
                timeRange = liveTimeRange
                selectedClips.removeAll()
                primaryClipID = nil
            }
        case .moveRange(let range, _, _):
            if !hasClips(in: range), let liveTimeRange { timeRange = liveTimeRange }
            else if let request = clipRequest, clipPreview != nil { submitClipPlacement(request) }
        }
        arrangementSelection.removeAll()
        resetSelectionDrag()
    }

    private func cancelSelectionDrag() {
        guard let drag = selectionDrag else { return }
        restingSelection = .init(ids: drag.previous, primary: drag.primary)
        cancelledClipDrag = !drag.touchSelection
        resetSelectionDrag()
    }

    private func resetSelectionDrag() {
        clipHighlights.display(restingSelection.ids)
        selectionDrag = nil
        liveTimeRange = nil
        rangeSnapFeedback.reset()
        clearClipPreview()
    }

    private struct MarqueeOverlay<Artwork: View>: View {
        let drag: TimelineMarqueeDrag
        @ViewBuilder let artwork: (CGRect) -> Artwork

        var body: some View {
            if let rect = drag.rectangle { artwork(rect) }
        }
    }

    private func selectionArtwork(_ rect: CGRect, opacity: Double) -> some View {
        Rectangle().fill(accent.opacity(opacity))
            .overlay { Rectangle().strokeBorder(accent, lineWidth: 1) }
            .frame(width: rect.width, height: rect.height)
            .offset(x: rect.minX, y: rect.minY)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    private var selectionPointerStyle: PointerStyle? {
        switch selectionDrag?.mode {
        case .timeRange: pointerStyle(for: .crosshair)
        case .moveRange(let range, _, _):
            pointerStyle(for: liveTimeRange == nil || hasClips(in: range) && clipPreview == nil ? .operationNotAllowed
                         : optionHeld ? .dragCopy : .closedHand)
        default: nil
        }
    }

    private func isClipEdge(in row: SoundDeskProject.Row, x: CGFloat, y: CGFloat) -> Bool {
        if case .edge? = clipHit(in: row, x: x, y: y)?.1 { return true }
        return false
    }

    private func rangePlacement(_ range: ClipTimeRange, from origin: CGPoint, to target: CGPoint, pointer: CGPoint,
                                anchor: Int, indices: [Int], newTrackIDs: [UUID], rows: [SoundDeskProject.Row])
        -> (ClipTimeRange, TimelineClipPlacement)? {
        guard let row = timelineDropRowIndex(at: pointer), let first = indices.min(), let last = indices.max(),
              indices.count == range.tracks.count else { return nil }
        let trackDelta: Int
        if !hasClips(in: range) {
            trackDelta = 0
        } else if row < rows.count {
            guard rows[row].id.subtrack == nil,
                  let track = previewTracks.firstIndex(where: { $0.id == rows[row].id.track }) else { return nil }
            trackDelta = min(previewTracks.count - 1 - last, max(-first, track - anchor))
        } else {
            trackDelta = previewTracks.count - first
        }
        let destinations = indices.map { $0 + trackDelta }
        var added: [TimelineClipPlacement.NewTrack] = []
        if let final = destinations.max(), final >= previewTracks.count {
            let count = final - previewTracks.count + 1
            guard count <= newTrackIDs.count else { return nil }
            for (offset, destination) in (previewTracks.count...final).enumerated() {
                let source = destinations.firstIndex(of: destination).map { previewTracks[indices[$0]] }
                let kind = source?.kind ?? "audio"
                added.append(.init(id: newTrackIDs[offset], kind: kind,
                                   instrumentFrom: kind == "midi" && !optionHeld ? source?.id : nil))
            }
        }
        let tracks = destinations.map { index in
            index < previewTracks.count ? previewTracks[index].id : newTrackIDs[index - previewTracks.count]
        }
        let length = range.end - range.start
        let scale = timelineScale
        let delta = (target.x - origin.x) * Double(currentProject.sampleRateHz) / scale
        let start = currentProject.clock.framePlacement(Double(range.start) + delta, within: 0...(UInt64.max - length),
                                                        scale: scale, snap: !shiftHeld && delta.rounded() != 0)
        rangeSnapFeedback.update(start.target)
        guard start.frame != range.start || destinations != indices else { return nil }
        let moved = ClipTimeRange(tracks: tracks, start: start.frame, end: start.frame + length)
        let edit = TimelineClipPlacement.RangeEdit(sources: range.tracks, start: range.start, end: range.end,
                                                   destinations: tracks, destinationStart: start.frame, copy: optionHeld)
        return (moved, .init(tracks: added, clips: [], range: edit))
    }

    private func beginClipDrag(track: SoundDeskProject.Row, clip: SoundDeskProject.Clip,
                               mode: ClipDrag.Mode, origin: CGPoint) {
        guard let anchor = previewTracks.firstIndex(where: { $0.id == track.id.track }) else { return }
        timeRange = nil
        let selection = selectedClips.contains(clip.id) ? selectedClips : [clip.id]
        var sources = [ClipDrag.Source(trackIndex: anchor, clip: clip, copyID: UUID())]
        for (index, track) in previewTracks.enumerated() {
            for other in track.clips where other.id != clip.id && selection.contains(other.id) {
                sources.append(.init(trackIndex: index, clip: other, copyID: UUID()))
            }
        }
        let indices = sources.map(\.trackIndex)
        guard let first = indices.min(), let last = indices.max() else { return }
        let edgeBounds: ClosedRange<UInt64>?
        switch mode {
        case .edge(let left, .repeat):
            edgeBounds = playback.clipLoopBounds(sources.map(\.clip.id), left)
        case .edge(let left, .trim) where sources.count == 1 && previewTracks[anchor].kind == "midi":
            edgeBounds = playback.midiTrimBounds(clip.id, left)
        default:
            edgeBounds = nil
        }
        clipDrag = ClipDrag(sources: sources, mode: mode, origin: origin, initialOffset: horizontalOffset,
                            addedTrackIDs: (first...last).map { _ in UUID() }, edgeBounds: edgeBounds, location: origin)
        clipLaneSnapFeedback.reset(to: track.id.track)
    }

    private func clipHit(in track: SoundDeskProject.Row, x: CGFloat, y: CGFloat, moveFromBody: Bool = false,
                         scale displayedScale: Double? = nil)
        -> (SoundDeskProject.Clip, ClipDrag.Mode)? {
        let scale = displayedScale ?? timelineScale
        if !optionHeld, track.icon == "waveform", y >= 0 {
            for clip in track.clips {
                let leftX = currentProject.seconds(clip.startFrame) * scale
                for geometry in fadeGeometries(clip, scale: scale) {
                    let localX = x - leftX
                    if abs(localX - geometry.handle.x) <= 5, abs(y - geometry.handle.y) <= 5 {
                        return (clip, .edge(left: geometry.left, kind: .fadeDuration))
                    }
                    if geometry.duration > 0, abs(localX - geometry.shape.x) <= 5, abs(y - geometry.shape.y) <= 5 {
                        return (clip, .edge(left: geometry.left, kind: .fadeShape))
                    }
                }
            }
        }
        let candidates = track.clips.filter { clip in
            let start = currentProject.seconds(clip.startFrame) * scale
            let end = currentProject.seconds(clip.endFrame) * scale
            return x >= start - 3 && x <= end + 3
        }
        guard let clip = candidates.first(where: { currentProject.seconds($0.startFrame) * scale <= x &&
            x < currentProject.seconds($0.endFrame) * scale }) ?? candidates.first,
              (-1..<rowHeight).contains(y) else { return nil }
        let start = currentProject.seconds(clip.startFrame) * scale
        let end = currentProject.seconds(clip.endFrame) * scale
        let left = abs(x - start) <= abs(x - end)
        let edge = left ? start : end
        if abs(x - edge) <= min(6, (end - start) / 2) {
            let repeatEdge = y < (rowHeight > clipTitleHeight ? clipTitleHeight : rowHeight / 2)
            let touching = track.icon == "waveform" && abs(x - edge) <= 3 && track.clips.contains { other in
                other.id != clip.id && (left ? other.endFrame == clip.startFrame : other.startFrame == clip.endFrame)
            }
            return (clip, .edge(left: left, kind: repeatEdge ? .repeat : touching ? .boundary : .trim))
        }
        return (y < clipTitleHeight || moveFromBody) ? (clip, .move) : nil
    }

    private func edgePlacement(_ drag: ClipDrag, left: Bool, kind: TimelineClipPlacement.Edge.Kind,
                               free: Bool, stretch: Bool) -> (TimelineClipPlacement, ClipSnap?) {
        let primary = drag.sources[0].clip
        let scale = timelineScale
        let actualKind: TimelineClipPlacement.Edge.Kind = stretch && !kind.isFade ? .stretch : kind
        let geometry = TimelineClipSnapGeometry(clock: currentProject.clock, scale: scale, sampleRate: currentProject.sampleRateHz)
        let translation = drag.location.x - drag.origin.x + horizontalOffset - drag.initialOffset
        let limits = actualKind == kind ? drag.edgeBounds : nil
        let delta = geometry.editEdge(translation, clip: primary, left: left, kind: actualKind, free: free, limits: limits)
        let snap = delta.target.map { ClipSnap(frame: $0, track: nil) }
        let request = TimelineClipPlacement.Edge(kind: actualKind, primary: primary.id,
                                                 clips: drag.sources.map { $0.clip.id }, left: left, delta: delta.frames,
                                                 levelDelta: (drag.origin.y - drag.location.y) / max(1, rowHeight - clipTitleHeight))
        return (TimelineClipPlacement(tracks: [], clips: [], edge: request), snap)
    }

    private func updateClipPreview(free: Bool, copy: Bool) {
        guard let clipDrag else { return }
        if beatSampleTarget != nil {
            clipPreview = nil
            clipRequest = nil
            SoundDeskCursor.dragCopy.set()
            return
        }
        let placement: (TimelineClipPlacement, ClipSnap?)?
        switch clipDrag.mode {
        case .move: placement = clipPlacement(for: clipDrag, free: free, copy: copy)
        case .edge(let left, let kind):
            placement = edgePlacement(clipDrag, left: left, kind: kind, free: free, stretch: copy)
        }
        let request = placement?.0
        if request != clipRequest {
            clipRequest = request
            let reply = request.flatMap(playback.preview)
            clipPreview = reply?.tracks
            previewPatterns = patterns(for: reply?.assets ?? [])
        }
        let snap = clipPreview?.isEmpty == false || request?.edge?.delta == 0 ? placement?.1 : nil
        let timeSnap = clipTimeSnapFeedback.reached(snap?.frame)
        let laneSnap = clipLaneSnapFeedback.reached(snap?.track)
        if timeSnap || laneSnap { TimelineSnapFeedback<Double>.pulse() }
        clipDragCursor.set()
    }

    private func updateModifiers(shift: Bool, option: Bool, command: Bool) {
        if commandHeld != command { commandHeld = command }
        guard shiftHeld != shift || optionHeld != option else { return }
        shiftHeld = shift
        optionHeld = option
        if let rulerPointer {
            rulerSnapFeedback.update(seekPlacement(at: rulerPointer, scale: timelineScale).target)
        }
        if let catalogDrag { updateCatalogPreview(catalogDrag) }
        if finderHover != nil, !finderImportInFlight {
            finderPointer.free = shift
            refreshFinderPreview()
        }
        updateSelectionDrag()
        updateClipPreview(free: shift, copy: option)
    }

    private struct FinderHover {
        let url: URL
        let track = UUID()
        let clip = UUID()
        let asset = UUID()
        var probe: SoundDeskPlayback.FileProbe?
        var request: TimelineClipPlacement.FilePreview?
        var preview: [SoundDeskProject.Track]?
        var beatSample: UUID?
        var fragmentIDs: [UUID: UUID] = [:]
    }

    @MainActor private final class FinderPointer {
        var point = CGPoint.zero
        var free = false
    }

    private struct FinderProbe {
        let id = UUID()
        let url: URL
        let rate: UInt32
        let task: Task<SoundDeskPlayback.FileProbe?, Never>
    }

    private enum FinderDestination {
        case clip(SoundDeskProject.Row?)
        case beat(UUID)
    }

    private var arrangementClipPreview: [SoundDeskProject.Track]? {
        finderHover?.preview ?? clipPreview ?? pendingClipPlacement?.tracks
    }

    private func displayedArrangementTrack(_ id: UUID) -> SoundDeskProject.Track? {
        arrangementClipPreview?.first { $0.id == id }
    }

    private var finderImportInFlight: Bool {
        preparingFinderDrop != nil || pendingClipEdit?.command?.action == .dropAudio
    }

    private func finderDestination(at point: CGPoint) -> FinderDestination? {
        guard canEditTimeline, workspace == .timeline, catalogDrag == nil, installedEffectDrag == nil,
              trackDragSelection == nil, selectionDrag == nil, clipDrag == nil, !arrangementDragging,
              let index = timelineDropRowIndex(at: point) else { return nil }
        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        guard rows.indices.contains(index) else { return .clip(nil) }
        let row = rows[index]
        if let subtrack = row.id.subtrack { return .beat(subtrack) }
        guard let track = previewTracks.first(where: { $0.id == row.id.track }) else { return nil }
        return (track.kind ?? "audio") == "audio" ? .clip(row) : nil
    }

    private func hoverFinderFile(_ url: URL?, _ point: CGPoint, _ free: Bool) -> Bool {
        guard !finderImportInFlight else { return false }
        if let finderExit {
            finderExit.cancel()
            self.finderExit = nil
        }
        let destination = finderDestination(at: point)
        guard let url = url ?? finderHover?.url else { return destination != nil }
        if finderHover?.url != url {
            finderSnapFeedback.reset()
            finderHover = .init(url: url)
        }
        finderPointer.point = point
        finderPointer.free = free
        refreshFinderPreview()
        if case .beat = destination { return true }
        return destination != nil && finderHover?.probe?.error == nil
    }

    private func refreshFinderPreview() {
        guard !finderImportInFlight, var hover = finderHover else { return }
        switch finderDestination(at: finderPointer.point) {
        case .beat(let id):
            finderSnapFeedback.reset()
            guard hover.beatSample != id || hover.preview != nil else { return }
            hover.preview = nil
            hover.request = nil
            hover.beatSample = id
            finderHover = hover
        case .clip(let row):
            let placement = finderPlacement(at: finderPointer.point, row: row, free: finderPointer.free)(hover.probe?.frames ?? 0)
            if updateFinderClipPreview(&hover, row: row, at: placement.frame) { finderHover = hover }
            finderSnapFeedback.update(hover.preview?.isEmpty == false && hover.probe?.error == nil ? placement.snap : nil)
            probeFinderFile()
        case nil:
            finderSnapFeedback.reset()
            guard hover.preview != nil || hover.beatSample != nil else { return }
            hover.preview = nil
            hover.request = nil
            hover.beatSample = nil
            finderHover = hover
        }
    }

    private func updateFinderClipPreview(_ hover: inout FinderHover, row: SoundDeskProject.Row?, at frame: UInt64) -> Bool {
        let frames = hover.probe?.frames ?? max(1, self.frame(at: 120 / timelineScale))
        let file = TimelineClipPlacement.FilePreview(track: row?.id.track,
            newTrack: hover.track, clip: hover.clip, asset: hover.asset, frame: min(frame, UInt64.max - frames),
            frames: frames, name: hover.url.lastPathComponent, path: hover.url.path, prepared: hover.probe?.frames != nil)
        guard hover.request != file else { return false }
        hover.beatSample = nil
        hover.request = file
        var preview = playback.preview(.init(tracks: [], clips: [], file: file))?.tracks ?? []
        if let id = row?.id.track, let original = previewTracks.first(where: { $0.id == id }),
           let index = preview.firstIndex(where: { $0.id == id }) {
            file.keepFragmentIDs(in: &preview[index], from: original, ids: &hover.fragmentIDs)
        }
        hover.preview = preview
        return true
    }

    private func probeFinderFile() {
        guard let hover = finderHover, hover.probe == nil else { return }
        let rate = currentProject.sampleRateHz
        guard finderProbe?.url != hover.url || finderProbe?.rate != rate else { return }
        finderProbe?.task.cancel()
        let probe = FinderProbe(url: hover.url, rate: rate,
                                task: Task { await SoundDeskPlayback.probeAudioFile(hover.url, sampleRate: rate) })
        finderProbe = probe
        Task {
            let result = await probe.task.value
            guard finderProbe?.id == probe.id else { return }
            finderProbe = nil
            if finderHover?.url == hover.url, currentProject.sampleRateHz == rate {
                finderHover?.probe = result ?? .init(.init(frames: nil, waveform: nil, error: "Audio preview is unavailable."))
            }
            refreshFinderPreview()
        }
    }

    private func finderPlacement(at point: CGPoint, row: SoundDeskProject.Row?, free: Bool)
        -> (UInt64) -> (frame: UInt64, snap: Double?) {
        guard point.x >= headerWidth + gutter else { return { _ in (0, nil) } }
        let coordinate = (point.x - headerWidth - gutter + horizontalOffset) / timelineScale
        let frame = frame(at: max(0, coordinate))
        let geometry = clipSnapGeometry
        let neighbors = previewTracks.first { $0.id == row?.id.track }?.clips ?? []
        return { length in
            let raw = min(frame, UInt64.max - length)
            guard !free else { return (raw, nil) }
            let shift = geometry.delta(0, minimum: -Double(raw), maximum: Double(UInt64.max - raw - length),
                edges: [(frames: [raw, raw + length], anchors: neighbors.flatMap { [$0.startFrame, $0.endFrame] })])
            let frame = geometry.clock.boundedFrame(Double(raw) + (shift?.delta ?? 0), within: 0...(UInt64.max - length),
                                                     scale: geometry.scale, snap: false)
            return (frame, shift?.frame)
        }
    }

    private func prepareFinderDrop(_ point: CGPoint, _ free: Bool, _ count: Int) -> (@MainActor @Sendable (URL?) -> Void)? {
        guard let destination = finderDestination(at: point) else { return nil }
        switch destination {
        case .beat(let id):
            guard count == 1 else { return nil }
            return { url in if let url, canEditTimeline { loadBeatSample(id, url, nil) } }
        case .clip(let row):
            _ = hoverFinderFile(nil, point, free)
            let placement = finderPlacement(at: point, row: row, free: free)
            let hover = finderHover
            let rate = currentProject.sampleRateHz
            let waiting = UUID()
            preparingFinderDrop = waiting
            return { url in
                guard preparingFinderDrop == waiting else { return }
                guard let url else {
                    endFinderDrop()
                    playbackError = "The dropped audio file could not be read."
                    return
                }
                if let probe = hover?.probe, hover?.url == url {
                    preparingFinderDrop = nil
                    commitFinderDrop(url, row: row, probe: probe, placement: placement)
                    return
                }
                let probe = finderProbe.flatMap { $0.url == url && $0.rate == rate ? $0.task : nil }
                Task {
                    let result: SoundDeskPlayback.FileProbe?
                    if let probe { result = await probe.value }
                    else { result = await SoundDeskPlayback.probeAudioFile(url, sampleRate: rate) }
                    guard preparingFinderDrop == waiting else { return }
                    preparingFinderDrop = nil
                    guard workspace == .timeline, canEditTimeline, currentProject.sampleRateHz == rate else {
                        endFinderDrop()
                        return
                    }
                    commitFinderDrop(url, row: row, probe: result, placement: placement)
                }
            }
        }
    }

    private func commitFinderDrop(_ url: URL, row: SoundDeskProject.Row?, probe: SoundDeskPlayback.FileProbe?,
                                  placement: (UInt64) -> (frame: UInt64, snap: Double?)) {
        guard workspace == .timeline, canEditTimeline else {
            endFinderDrop()
            return
        }
        guard let length = probe?.frames else {
            playbackError = probe?.error ?? "Audio preview is unavailable."
            endFinderDrop()
            return
        }
        let result = placement(length)
        var hover = finderHover.flatMap { $0.url == url ? $0 : nil } ?? .init(url: url)
        hover.probe = probe
        _ = updateFinderClipPreview(&hover, row: row, at: result.frame)
        finderSnapFeedback.update(hover.preview?.isEmpty == false ? result.snap : nil)
        finderHover = hover
        let request = TimelineClipPlacement(tracks: [], clips: [], command: .init(action: .dropAudio, clips: [],
            primary: nil, track: row?.id.track, frame: result.frame, path: url.path))
        if playback.importAudio(url, using: request, prepared: probe) { pendingClipPlacement = .init(request: request) }
        else {
            endFinderDrop()
            submitAudio(false)
        }
    }

    private func scheduleFinderExit() {
        guard !finderImportInFlight, finderHover != nil, finderExit == nil else { return }
        finderExit = Task { @MainActor in
            // A new drop update can follow an exit while SwiftUI lays out the preview.
            try? await Task.sleep(for: .milliseconds(80))
            guard !Task.isCancelled, !finderImportInFlight else { return }
            endFinderDrop()
        }
    }

    private func endFinderDrop() {
        finderExit?.cancel()
        finderExit = nil
        preparingFinderDrop = nil
        finderHover = nil
        finderSnapFeedback.reset()
        finderProbe?.task.cancel()
        finderProbe = nil
    }

    private func timelineDropRowIndex(at pointer: CGPoint) -> Int? {
        guard (0..<(headerWidth + gutter + viewportWidth)).contains(pointer.x),
              (laneTop..<max(laneTop, scrollingTrackBottom)).contains(pointer.y)
        else { return nil }
        return Int((pointer.y - laneTop + verticalOffset) / rowHeight)
    }

    private func clipPlacement(for drag: ClipDrag, free: Bool, copy: Bool) -> (TimelineClipPlacement, ClipSnap?)? {
        let pointer = drag.location
        guard let rowIndex = timelineDropRowIndex(at: pointer) else { return nil }

        let rows = timelineRows(in: previewTracks, collapsed: collapsedTracks)
        let anchor = drag.sources[0].trackIndex
        let indices = drag.sources.map(\.trackIndex)
        guard let first = indices.min(), let last = indices.max() else { return nil }
        let trackDelta: Int
        if rowIndex >= rows.count {
            trackDelta = previewTracks.count - first
        } else {
            let row = rows[rowIndex]
            guard row.id.subtrack == nil, let target = previewTracks.firstIndex(where: { $0.id == row.id.track })
            else { return nil }
            trackDelta = min(previewTracks.count - 1 - last, max(-first, target - anchor))
        }

        var newTracks: [TimelineClipPlacement.NewTrack] = []
        let destinations = drag.sources.map { $0.trackIndex + trackDelta }
        if let final = destinations.max(), final >= previewTracks.count {
            for index in previewTracks.count...final {
                let source = destinations.firstIndex(of: index).map { drag.sources[$0] }
                let sourceTrack = source.map { previewTracks[$0.trackIndex] }
                let kind = sourceTrack?.kind ?? "audio"
                newTracks.append(.init(id: drag.addedTrackIDs[index - previewTracks.count], kind: kind,
                                       instrumentFrom: kind == "midi" && !copy ? sourceTrack?.id : nil))
            }
        }

        let scale = timelineScale
        let moving = copy ? Set<UUID>() : Set(drag.sources.map(\.clip.id))
        let edges = zip(drag.sources, destinations).map { source, index in
            let neighbors = index < previewTracks.count ? previewTracks[index].clips : []
            let anchors = neighbors.filter { !moving.contains($0.id) }.flatMap { [$0.startFrame, $0.endFrame] }
            return (frames: [source.clip.startFrame, source.clip.endFrame], anchors: anchors)
        }
        let translation = pointer.x - drag.origin.x + horizontalOffset - drag.initialOffset
        let delta = clipSnapGeometry.groupDelta(translation, clips: drag.sources.map(\.clip), free: free, edges: edges)
        let newLaneIDs = newTracks.map(\.id)
        var moves: [TimelineClipPlacement.Move] = []
        for (source, index) in zip(drag.sources, destinations) {
            let trackID: UUID
            if index < previewTracks.count {
                let track = previewTracks[index]
                trackID = track.id
                if !engineTrackIDs.contains(trackID), !newTracks.contains(where: { $0.id == trackID }) {
                    newTracks.append(.init(id: trackID, kind: track.kind ?? "audio", name: track.name))
                }
            } else {
                trackID = newLaneIDs[index - previewTracks.count]
            }
            let start = currentProject.clock.boundedFrame(Double(source.clip.startFrame) + delta.frames,
                                                    within: 0...(UInt64.max - source.clip.lengthFrames),
                                                    scale: scale, snap: false)
            moves.append(.init(source: source.clip.id, id: copy ? source.copyID : source.clip.id,
                               track: trackID, frame: start))
        }
        return (TimelineClipPlacement(tracks: newTracks, clips: moves),
                ClipSnap(frame: delta.snap?.frame, track: moves.first?.track))
    }

    private var clipSnapGeometry: TimelineClipSnapGeometry {
        .init(clock: currentProject.clock, scale: timelineScale, sampleRate: currentProject.sampleRateHz)
    }

    private func invalidGhosts(in track: SoundDeskProject.Row, request: TimelineClipPlacement) -> [SoundDeskProject.Clip] {
        guard track.id.subtrack == nil, let clipDrag else { return [] }
        return request.clips.filter { $0.track == track.id.track }.compactMap { move in
            guard var clip = clipDrag.sources.first(where: { $0.clip.id == move.source })?.clip else { return nil }
            clip.id = move.id
            clip.startFrame = move.frame
            return clip
        }
    }

    private func cancelClipDrag() {
        cancelSamplerClipDrag()
        if clipDrag != nil { cancelledClipDrag = true }
        clearClipPreview()
    }

    private var clipDragCursor: SoundDeskCursor {
        if beatSampleTarget != nil { return .dragCopy }
        guard clipPreview != nil else { return SoundDeskCursor.operationNotAllowed }
        if case .edge(let left, let kind) = clipDrag?.mode {
            return TimelineClipEdgePointer.cursor(for: kind, left: left, option: optionHeld, shift: shiftHeld)
        }
        return optionHeld ? SoundDeskCursor.dragCopy : SoundDeskCursor.closedHand
    }

    private var clipDragPointerStyle: PointerStyle {
        pointerStyle(for: clipDragCursor)
    }

    private func pointerStyle(for cursor: SoundDeskCursor) -> PointerStyle {
        return TimelineClipEdgePointer.style(cursor)
    }

    private func clearClipPreview() {
        clipTimeSnapFeedback.reset()
        clipLaneSnapFeedback.reset()
        if clipDrag != nil, appearsActive { SoundDeskCursor.arrow.set() }
        clipDrag = nil
        beatSampleTarget = nil
        clipRequest = nil
        clipPreview = nil
        previewPatterns.removeAll()
    }

    private func patterns(for assets: [SoundDeskProject.Asset]) -> [UUID: ClipPattern] {
        var result: [UUID: ClipPattern] = [:]
        for asset in assets {
            if let midi = asset.midiPattern {
                result[asset.id] = ClipPattern(midi: midi)
            } else if let beat = asset.beatPattern,
                      let instrument = previewTracks.compactMap(\.beat).first(where: { $0.id == beat.instrumentId }) {
                result[asset.id] = ClipPattern(beat: beat.pattern, rows: instrument.subtracks.map(\.id))
            }
        }
        return result
    }

    private func finishClipEdit(_ reply: TimelineClipPlacement.Reply) {
        guard let request = pendingClipEdit else { return }
        defer {
            pendingClipPlacement = nil
            if request.command?.action == .dropAudio { endFinderDrop() }
        }
        if let error = reply.error {
            playbackError = error
        } else if let tracks = reply.tracks {
            for track in tracks {
                engineTrackIDs.insert(track.id)
                if let index = previewTracks.firstIndex(where: { $0.id == track.id }) {
                    previewTracks[index].clips = track.clips
                } else {
                    previewTracks.append(track)
                    modulationRevision &+= 1
                    let rows = project.visibleRows(collapsed: [], in: [track])
                    mutedTracks.formUnion(rows.filter(\.muted).map(\.id))
                    soloedTracks.formUnion(rows.filter(\.soloed).map(\.id))
                }
            }
            if let order = reply.trackOrder {
                let tracks = Dictionary(uniqueKeysWithValues: previewTracks.map { ($0.id, $0) })
                previewTracks = order.compactMap { tracks[$0] }
            }
            editedPatterns.merge(patterns(for: reply.assets ?? [])) { _, updated in updated }
            if let assets = reply.assets { catalogAssets.append(contentsOf: assets) }
            if request.editor != nil || request.midiEdits != nil { return }
            if let token = reply.clipboardToken { SoundDeskPasteboard.shared.writeClipToken(token) }
            if let range = request.range {
                timeRange = range.destinations.flatMap { tracks in
                    range.destinationStart.map { start in
                        ClipTimeRange(tracks: tracks, start: start, end: start + (range.end - range.start))
                    }
                }
                return
            }
            timeRange = nil
            if request.command?.action.preservesSelection == true {
                selectedClips.formIntersection(previewTracks.lazy.flatMap(\.clips).map(\.id))
                return
            }
            let selection = reply.incoming.map(Set.init) ?? request.selection
            selectedClips = selection.intersection(previewTracks.lazy.flatMap(\.clips).map(\.id))
            if let destination = reply.destination {
                selectedTracks = [.init(track: destination)]
                primaryClipID = reply.incoming?.first
            } else if let first = request.clips.first {
                selectedTracks = [.init(track: first.track)]
                if selectedClips.contains(first.id) { primaryClipID = first.id }
            } else if let primary = request.edge?.primary,
                      let track = previewTracks.first(where: { $0.clips.contains { $0.id == primary } }) {
                selectedTracks = [.init(track: track.id)]
            }
            selectTracksForClips()
        }
    }

    private func fadeGeometries(_ clip: SoundDeskProject.Clip, scale: Double) -> [TimelineFadeGeometry] {
        guard rowHeight > clipTitleHeight else { return [] }
        return TimelineFadeGeometry.edges(for: clip, titleHeight: clipTitleHeight, height: rowHeight,
                                   pointsPerFrame: scale / Double(currentProject.sampleRateHz))
    }

    private func crossfadeChrome(_ clips: [SoundDeskProject.Clip], track: SoundDeskProject.Row, grid: TimelineGrid,
                                 layouts: [SoundDeskProject.Clip.ID: TimelineCrossfadeLayout],
                                 background: Bool, selectedIDs: Set<UUID> = []) -> some View {
        Canvas { context, size in
            for clip in clips {
                guard let layout = layouts[clip.id] else { continue }
                let start = currentProject.seconds(clip.startFrame) * grid.scale - grid.offset + layout.leadingHeaderOffset
                let end = currentProject.seconds(clip.endFrame) * grid.scale - grid.offset + layout.trailingHeaderOffset
                guard end > start, start < size.width, end > 0 else { continue }
                let bounds = CGRect(x: start, y: 0, width: end - start, height: size.height)
                let clipShape = RoundedRectangle(cornerRadius: clipCornerRadius)
                let shape = clipShape.path(in: bounds)
                let tint = color(clip.color ?? track.color)
                let muted = clip.muted == true || mutedTracks.contains(track.id)
                var style = context
                style.clip(to: shape)
                if background {
                    style.opacity = muted ? 0.55 : 1
                    style.fill(shape, with: .color(trackBackground.opacity(0.35)))
                    style.fill(shape, with: .color(tint.opacity(0.16)))
                    continue
                }
                let title = CGRect(x: start, y: 0, width: bounds.width, height: clipTitleHeight)
                var header = style
                header.clip(to: Path(title))
                header.fill(Path(title), with: .color(trackBackground))
                let tintOpacity = 1 - (1 - 0.23) * (1 - 0.16)
                header.fill(Path(title), with: .color(tint.opacity(tintOpacity * (muted ? 0.55 : 1))))
                header.draw(Text(clip.name)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(.primary.opacity(muted ? 0.55 : 1)),
                    at: CGPoint(x: start + clipTitleInset(for: bounds.width), y: title.midY), anchor: .leading)
                let ghost = clipPreview != nil && clipRequest?.clips.contains { $0.id == clip.id } == true
                let selected = selectedIDs.contains(clip.id)
                let lineWidth: CGFloat = selected || ghost ? 2 : 1
                let outline = clipShape.inset(by: lineWidth / 2).path(in: bounds)
                style.opacity = ghost ? 0.75 : muted ? 0.55 : 1
                style.stroke(outline, with: .color(selected || ghost ? accent : tint.opacity(0.7)),
                             style: StrokeStyle(lineWidth: lineWidth, dash: ghost ? [4, 3] : []))
            }
        }
        .frame(width: grid.viewport, height: rowHeight)
        .clipped()
        .offset(x: grid.offset)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func fadeArtwork(_ clips: [SoundDeskProject.Clip], track: SoundDeskProject.Row, grid: TimelineGrid) -> some View {
        Canvas { context, size in
            for clip in clips {
                let start = currentProject.seconds(clip.startFrame) * grid.scale - grid.offset
                let lowerFade = lowerEditorClipPreview && clipRequest?.edge?.kind.isFade == true
                    && clipRequest?.edge?.primary == clip.id
                let hovered = hoveredClip == clip.id || clipDrag?.sources.first?.clip.id == clip.id || lowerFade
                let handles = hovered && (!optionHeld || activeFadeDrag || lowerFade)
                for geometry in fadeGeometries(clip, scale: grid.scale) {
                    geometry.paint(in: context, offset: start, viewport: 0...size.width,
                                   showCurve: hovered, showHandles: handles) { bounds in
                        crossfadeArtwork(clip, geometry: geometry, bounds: bounds, clips: clips,
                                         track: track, context: context)
                    }
                }
            }
        }
        .frame(width: grid.viewport, height: rowHeight)
        .clipped()
        .offset(x: grid.offset)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func crossfadeArtwork(_ clip: SoundDeskProject.Clip, geometry: TimelineFadeGeometry,
                                  bounds: CGRect, clips: [SoundDeskProject.Clip], track: SoundDeskProject.Row,
                                  context: GraphicsContext) {
        let frames = Double(geometry.fade.lengthFrames)
        let neighbor = clips.first { other in
            other.id != clip.id && (geometry.left ? other.endFrame == clip.startFrame : clip.endFrame == other.startFrame)
        }
        let ownerStart = geometry.left ? -frames : Double(clip.lengthFrames)
        let owner = sourceWaveforms[clip.assetId]?.segment(for: clip, localStart: ownerStart, visibleLength: frames)
        let other = neighbor.flatMap { neighbor in
            sourceWaveforms[neighbor.assetId]?.segment(for: neighbor, localStart: geometry.left ? Double(neighbor.lengthFrames) - frames : 0,
                             visibleLength: frames)
        }
        if let owner {
            let ink = waveformColor(clip, track: track, opacity: crossfadeWaveformOpacity(clip, track: track))
            Self.paintWaveform(owner, bounds: bounds, ink: ink, context: context) { progress in
                let position = geometry.left ? progress : 1 - progress
                return timeline_audio_fade_gain(Float(position), geometry.fade.midpoint,
                                                geometry.fade.midpointPosition ?? SoundDeskDefaults.shared.fadeMidpointPosition, false)
            }
        }
        if let other, let neighbor {
            let ink = waveformColor(neighbor, track: track, opacity: crossfadeWaveformOpacity(neighbor, track: track))
            Self.paintWaveform(other, bounds: bounds, ink: ink, context: context) { progress in
                let position = geometry.left ? progress : 1 - progress
                return timeline_audio_fade_gain(Float(position), geometry.fade.midpoint,
                                                geometry.fade.midpointPosition ?? SoundDeskDefaults.shared.fadeMidpointPosition, true)
            }
        }
    }

    private func waveformColor(_ clip: SoundDeskProject.Clip, track: SoundDeskProject.Row, opacity: Double = 0.57) -> Color {
        return Color.primary.mix(with: color(clip.color ?? track.color), by: 0.16)
            .opacity(opacity)
    }

    private func crossfadeWaveformOpacity(_ clip: SoundDeskProject.Clip, track: SoundDeskProject.Row) -> Double {
        clip.muted == true || mutedTracks.contains(track.id) ? 0.57 * 0.55 : 0.57
    }

    private var activeFadeDrag: Bool {
        if case .edge(_, let kind) = clipDrag?.mode {
            return kind.isFade
        }
        return false
    }

    static func paintWaveform(_ waveform: SoundDeskProject.Waveform, bounds: CGRect, ink: Color,
                               context: GraphicsContext, magnification: Float = 1, gain: (Double) -> Float) {
        let channelHeight = bounds.height / CGFloat(waveform.channels.count)
        let amplitude = channelHeight * 0.42
        let binCount = waveform.binCount
        let positions = (0...binCount).map { index in
            let progress = Double(index) / Double(binCount)
            return (x: bounds.minX + progress * bounds.width, gain: gain(progress) * magnification)
        }
        for (channel, peaks) in waveform.channels.enumerated() {
            let center = bounds.minY + (CGFloat(channel) + 0.5) * channelHeight
            let path = Path { path in
                for (index, position) in positions.enumerated() {
                    let peak = peaks[min(index, binCount - 1)].maximum * position.gain
                    let point = CGPoint(x: position.x, y: center - CGFloat(min(1, max(-1, peak))) * amplitude)
                    if index == 0 { path.move(to: point) }
                    else { path.addLine(to: point) }
                }
                for (index, position) in positions.enumerated().reversed() {
                    let peak = peaks[min(index, binCount - 1)].minimum * position.gain
                    path.addLine(to: CGPoint(x: position.x, y: center - CGFloat(min(1, max(-1, peak))) * amplitude))
                }
                path.closeSubpath()
            }
            context.fill(path, with: .color(ink))
        }
    }

    static func edgeGain(_ clip: SoundDeskProject.Clip, progress: Double) -> Float {
        guard let fades = clip.fades else { return 1 }
        let local = progress * Double(clip.lengthFrames)
        func gain(_ fade: SoundDeskProject.Clip.Fade, position: Double) -> Float {
            guard fade.lengthFrames > 0, fade.crossfade != true else { return 1 }
            return timeline_audio_fade_gain(Float(position / Double(fade.lengthFrames)), fade.midpoint,
                                           fade.midpointPosition ?? SoundDeskDefaults.shared.fadeMidpointPosition, false)
        }
        return min(gain(fades.fadeIn, position: local),
                   gain(fades.fadeOut, position: max(0, Double(clip.lengthFrames - 1) - local)))
    }

    private func selectTracksForClips(fallback: SoundDeskProject.Row.ID? = nil) {
        primaryClipID = primaryClip?.id
        let ids = selectedClips
        let owners = ids.isEmpty ? [] : previewTracks.compactMap { track -> SoundDeskProject.Row.ID? in
            track.clips.contains { ids.contains($0.id) } ? .init(track: track.id) : nil
        }
        if !owners.isEmpty {
            selectedTracks = Set(owners)
            mixerMasterSelected = false
        } else if let fallback {
            selectedTracks = [fallback]
            mixerMasterSelected = false
        }
    }

    private func activateTimelineClip(_ clip: SoundDeskProject.Clip, on track: SoundDeskProject.Row.ID) {
#if os(macOS)
        // A hosted row cannot see intervening clicks outside its own view.
        if inputGeometry.trackClicks.isDoubleClick(on: .clip(clip.id), event: SoundDeskInput.event) {
            showLowerEditor(for: clip, track: track, fit: true)
            return
        }
#endif
        selectClip(clip, on: track)
    }

    private func selectClip(_ clip: SoundDeskProject.Clip, on track: SoundDeskProject.Row.ID, fromEditor: Bool = false) {
        guard !draggingClip else { return }
        finishTrackRename()
        clipKeyboardScope = fromEditor ? .editor : .timeline
        keyboardFocus = fromEditor ? .editor : .timeline
        if !fromEditor {
            lowerEditorTrack = nil
        }
        arrangementSelection.removeAll()
        timeRange = nil
        if extendsSelection {
            toggleSelection(clip.id, in: &selectedClips)
            if selectedClips.contains(clip.id) { primaryClipID = clip.id }
            selectTracksForClips(fallback: track)
        } else {
            selectedTracks = [track]
            mixerMasterSelected = false
            selectedClips = [clip.id]
            primaryClipID = clip.id
        }
    }

    private func crossfadeHits(_ clips: [SoundDeskProject.Clip], track: SoundDeskProject.Row, grid: TimelineGrid)
        -> some View {
        ForEach(clips) { clip in
            ForEach(fadeGeometries(clip, scale: grid.scale).filter { $0.crossfade && $0.duration > 0 },
                    id: \.left) { geometry in
                Color.clear
                    .frame(width: geometry.duration, height: rowHeight)
                    .contentShape(Rectangle())
                    .onTapGesture { activateTimelineClip(clip, on: track.id) }
#if os(iOS)
                    .simultaneousGesture(TapGesture(count: 2).onEnded { showLowerEditor(for: clip, track: track.id, fit: true) })
#endif
                    .contextMenu { clipContextMenu(clip, on: track.id) }
                    .onHover { hovered in
                        if hovered { hoveredClip = clip.id }
                        else if hoveredClip == clip.id { hoveredClip = nil }
                    }
                    .offset(x: currentProject.seconds(clip.startFrame) * grid.scale + min(geometry.zero, geometry.full))
                    .accessibilityHidden(true)
            }
        }
    }

    @ViewBuilder
    private func recordingClip(_ track: SoundDeskProject.Row, grid: TimelineGrid) -> some View {
        if let preview = playbackReadings.recording.preview {
            let route = preview.audio?.tracks.first { $0.track == track.id.track }?.route
            let midi = preview.midi.first { $0.track == track.id.track }
            if route != nil || midi != nil {
                let head = preview.sealedAt ?? playbackReadings.recording.head
                let end = midi.map { $0.active ? max($0.end, head) : $0.end } ?? head
                let startX = currentProject.seconds(preview.start) * grid.scale
                let visibleStart = max(grid.offset, startX)
                let visibleEnd = min(grid.offset + grid.viewport, currentProject.seconds(end) * grid.scale)
                if visibleEnd > visibleStart {
                    let framesPerPoint = Double(currentProject.sampleRateHz) / grid.scale
                    RecordingClip(size: .init(width: visibleEnd - visibleStart, height: rowHeight),
                                          titleHeight: clipTitleHeight,
                                          sourceOffset: visibleStart - startX,
                                          firstVisibleFrame: preview.start + UInt64((visibleStart - startX) * framesPerPoint),
                                          framesPerPoint: framesPerPoint,
                                          audio: preview.audio, route: route, notes: midi?.notes ?? [], end: end)
                        .offset(x: visibleStart)
                }
            }
        }
    }

    private func laneSurface(_ track: SoundDeskProject.Row, index: Int) -> some View {
        let fill = selectedTracks.contains(track.id) ? selectedTrackLaneFill : .primary.opacity(index.isMultiple(of: 2) ? 0.023 : 0)
        return Rectangle()
            .fill(fill)
            .frame(height: rowHeight)
            .overlay(alignment: .bottom) { Rectangle().fill(laneDivider).frame(height: 1) }
    }

    // Plain audio buttons have no clock-dependent pattern or loop marks. Keep
    // their artwork stable while the surrounding lane changes input modes.
    // Individual highlights remain live inside the layer.
    private struct AudioLaneContent: Equatable {
        let row: SoundDeskProject.Row.ID
        let clips: [SoundDeskProject.Clip]
        let source: ClipAnalysisSource
        let height: CGFloat
        let scale: Double
        let tint: Color
        let accent: Color
        let background: Color
        let muted: Bool
        let window: TimelineClipWindow
    }

    private func audioLaneContent(_ track: SoundDeskProject.Row, grid: TimelineGrid) -> AudioLaneContent? {
        guard track.icon == "waveform", finderHover == nil, arrangementClipPreview == nil,
              !track.clips.contains(where: { $0.repeat != nil }) else { return nil }
        return .init(row: track.id, clips: track.clips, source: analysisSource,
                     height: rowHeight, scale: grid.scale, tint: color(track.color),
                     accent: accent, background: trackBackground, muted: mutedTracks.contains(track.id),
                     window: TimelineClipWindow(offset: grid.offset, viewport: grid.viewport))
    }

    @ViewBuilder
    private func clipButtons(_ track: SoundDeskProject.Row, grid: TimelineGrid, preview: SoundDeskProject.Track?,
                             layouts: [UUID: TimelineCrossfadeLayout]) -> some View {
        let buttons = ZStack(alignment: .topLeading) {
            ForEach(track.clips) { clip in
                clipButton(clip, track: track, grid: grid, crossfade: layouts[clip.id])
                    .opacity(preview?.clips.contains(clip) == false ? 0 : 1)
                    .offset(x: currentProject.seconds(clip.startFrame) * grid.scale)
            }
        }
#if os(macOS)
        if track.icon == "waveform" && !track.clips.isEmpty {
            // Limit the native view to the visible strip and one viewport of
            // overscan on either side, even at the maximum project zoom.
            let window = TimelineClipWindow(offset: grid.offset, viewport: grid.viewport)
            TimelineClipHost {
                // The hosting view receives clicks in the gaps between clips.
                // Keep the same lane action behind the buttons inside it.
                ZStack(alignment: .topLeading) {
                    Color.clear.contentShape(Rectangle()).accessibilityHidden(true)
                        .onTapGesture { tapLane(track.id) }
                    buttons.offset(x: -window.start)
                }
            }
            .frame(width: window.width, height: rowHeight)
            .offset(x: window.start)
        } else {
            buttons
        }
#else
        buttons
#endif
    }

    private func lane(_ track: SoundDeskProject.Row, index: Int, width: CGFloat, grid: TimelineGrid,
                      layout: TimelineMarqueeDrag.Layout, isNew: Bool = false) -> some View {
        let preview = track.id.subtrack == nil ? displayedArrangementTrack(track.id.track) : nil
        let visibleClips = preview?.clips ?? track.clips
        let layouts = track.icon == "waveform"
            ? TimelineCrossfadeLayout.resolve(visibleClips, pointsPerFrame: grid.scale / Double(currentProject.sampleRateHz)) : [:]
        return ZStack(alignment: .topLeading) {
            laneClickSurface(track, index: index, scale: grid.scale)
            if !layouts.isEmpty {
                crossfadeChrome(visibleClips, track: track, grid: grid, layouts: layouts, background: true)
            }
            if !isNew {
                StablePreview(value: audioLaneContent(track, grid: grid)) {
                    clipButtons(track, grid: grid, preview: preview, layouts: layouts)
                }.equatable()
            }
            if let preview {
                ForEach(preview.clips.filter { isNew || !track.clips.contains($0) }) { clip in
                    let fileGhost = finderHover?.clip == clip.id
                    clipButton(clip, track: track, grid: grid,
                               crossfade: layouts[clip.id],
                               ghost: fileGhost ? (finderHover?.probe?.error == nil ? accent : .red)
                                   : catalogIncoming.contains(clip.id) || clipRequest?.clips.contains { $0.id == clip.id } == true ? accent : nil)
                        .offset(x: currentProject.seconds(clip.startFrame) * grid.scale)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            } else if clipPreview == nil, let request = clipRequest {
                ForEach(invalidGhosts(in: track, request: request)) { clip in
                    clipButton(clip, track: track, grid: grid, ghost: .red)
                        .offset(x: currentProject.seconds(clip.startFrame) * grid.scale)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
        }
        .overlay(alignment: .topLeading) {
            if !isNew && track.canArm && recording {
                SoundDeskLiveView { recordingClip(track, grid: grid) }
            }
        }
        .frame(width: width, height: rowHeight, alignment: .topLeading)
        .background(alignment: .topLeading) {
            if trackDragOrigins[track.id] != nil {
                laneBackground.overlay(alignment: .topLeading) {
                    grid.lines(.lanes)
                        .frame(width: grid.viewport, height: rowHeight)
                        .offset(x: horizontalOffset)
                }
                .allowsHitTesting(false)
            }
        }
        .overlay(alignment: .topLeading) {
            if track.icon == "waveform" {
                fadeArtwork(visibleClips, track: track, grid: grid)
            }
        }
        .overlay(alignment: .topLeading) {
            if !layouts.isEmpty {
                SoundDeskLiveView {
                    crossfadeChrome(visibleClips, track: track, grid: grid, layouts: layouts,
                                    background: false, selectedIDs: Set(layouts.keys.filter(clipSelected)))
                }
            }
        }
        .overlay(alignment: .topLeading) {
            if track.icon == "waveform", !isNew {
                ZStack(alignment: .topLeading) { crossfadeHits(track.clips, track: track, grid: grid) }
            }
        }
        .overlay(alignment: .topLeading) {
            let range = selectionDrag == nil ? timeRange : liveTimeRange
            if let range, track.id.subtrack == nil, range.tracks.contains(track.id.track) {
                selectionArtwork(CGRect(x: currentProject.seconds(range.start) * grid.scale, y: 0,
                                        width: currentProject.seconds(range.end - range.start) * grid.scale,
                                        height: rowHeight), opacity: 0.18)
            }
        }
        .contentShape(Rectangle())
        .modifier(TimelineClipHoverPointer { point in
            guard !isNew, audioReady, track.id.subtrack == nil, clipDrag == nil, selectionDrag == nil,
                  pendingClipEdit == nil, pendingTrackMove == nil, pendingTimingEdit == nil, !historyPending,
                  trackDragSelection == nil, !arrangementDragging, catalogDrag == nil,
                  let (_, mode) = clipHit(in: track, x: point.x, y: point.y, scale: grid.scale)
            else { return nil }
            if commandHeld { return pointerStyle(for: .crosshair) }
            switch mode {
            case .move: return optionHeld ? pointerStyle(for: .dragCopy) : .grabIdle
            case .edge(let left, let kind):
                return TimelineClipEdgePointer.style(
                    TimelineClipEdgePointer.cursor(for: kind, left: left, option: optionHeld, shift: shiftHeld))
            }
        })
        .highPriorityGesture(clipGesture(track: track, layout: layout))
        .allowsHitTesting(!isNew)
    }

#if os(macOS)
    private func tapLane(_ id: SoundDeskProject.Row.ID, pattern: (x: CGFloat, scale: Double)? = nil) {
        let event = SoundDeskInput.event
        let flags = event?.modifierFlags ?? SoundDeskEvent.modifierFlags
        guard !flags.contains(.control) else { return }
        let doubleClick = inputGeometry.trackClicks.isDoubleClick(on: .lane(id), event: event)
        if doubleClick, let pattern {
            _ = createPattern(in: id.track, at: pattern.x, scale: pattern.scale,
                              free: flags.contains(.shift), fromEditor: false)
        } else {
            selectTrackFromTimelineLane(id)
        }
    }
#endif

    @ViewBuilder
    private func laneClickSurface(_ track: SoundDeskProject.Row, index: Int, scale: Double) -> some View {
        let surface = laneSurface(track, index: index).contentShape(Rectangle()).accessibilityHidden(true)
        let canCreatePattern = track.id.subtrack == nil && (track.icon == "pianokeys" || track.icon == "square.grid.3x3")
#if os(macOS)
        surface.onTapGesture(coordinateSpace: .local) { point in
            tapLane(track.id, pattern: canCreatePattern ? (point.x, scale) : nil)
        }
#else
        if canCreatePattern {
            let doubleClick = SpatialTapGesture(count: 2).onEnded { value in
                let flags = SoundDeskInput.event?.modifierFlags ?? SoundDeskEvent.modifierFlags
                guard !flags.contains(.control) else { return }
                _ = createPattern(in: track.id.track, at: value.location.x, scale: scale,
                                  free: flags.contains(.shift), fromEditor: false)
            }
            surface.gesture(doubleClick.exclusively(before: TapGesture().onEnded { _ in
                selectTrackFromTimelineLane(track.id)
            }))
        } else {
            surface.onTapGesture { selectTrackFromTimelineLane(track.id) }
        }
#endif
    }

    private func clipTitleInset(for width: CGFloat) -> CGFloat {
        min(7, max(0, (width - 8) / 2))
    }

    private struct ClipWaveform: View, Equatable {
        let source: SoundDeskProject.Waveform
        let clip: SoundDeskProject.Clip
        let crossfade: TimelineCrossfadeLayout?
        let ink: Color

        var body: some View {
            Canvas(rendersAsynchronously: true) { context, size in
                guard let segment = source.segment(for: clip) else { return }
                if segment.channels.count == 2 {
                    let divider = Path(CGRect(x: 0, y: size.height / 2 - 0.5, width: size.width, height: 1))
                    context.fill(divider, with: .color(.primary.opacity(0.08)))
                }
                let inset: CGFloat = crossfade == nil ? 4 : 0
                let bounds = CGRect(origin: .zero, size: size).insetBy(dx: inset, dy: 0)
                guard bounds.width > 0 else { return }
                var waveform = context
                if let crossfade {
                    let left = crossfade.leadingOverlap
                    let right = size.width - crossfade.trailingOverlap
                    guard right > left else { return }
                    waveform.clip(to: Path(CGRect(x: left, y: 0, width: right - left, height: size.height)))
                }
                SoundDeskWorkspace.paintWaveform(segment, bounds: bounds, ink: ink, context: waveform) {
                    SoundDeskWorkspace.edgeGain(clip, progress: $0)
                }
            }
        }
    }

    private func clipButton(_ clip: SoundDeskProject.Clip, track: SoundDeskProject.Row, grid: TimelineGrid,
                            crossfade: TimelineCrossfadeLayout? = nil,
                            ghost: Color? = nil) -> some View {
        let width = currentProject.seconds(clip.lengthFrames) * grid.scale
        let tint = color(clip.color ?? track.color)
        let shape = RoundedRectangle(cornerRadius: crossfade == nil ? clipCornerRadius : 0)
        let titleHeight = clipTitleHeight
        let button = Button {
            activateTimelineClip(clip, on: track.id)
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                if crossfade != nil {
                    Color.clear.frame(height: titleHeight)
                } else {
                    Text(clip.name)
                        .font(.system(size: 11, weight: .semibold))
                        .lineLimit(1)
                        .padding(.horizontal, clipTitleInset(for: width))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .frame(height: titleHeight)
                        .background(tint.opacity(0.23))
                }
                if rowHeight > titleHeight {
                    if let pattern = previewPatterns[clip.assetId] ?? pendingClipPlacement?.patterns[clip.assetId] ?? editedPatterns[clip.assetId] ?? currentProject.patterns[clip.assetId] {
                        patternMarks(pattern, clip: clip, grid: grid)
                    } else if let source = finderHover?.asset == clip.assetId ? finderHover?.probe?.waveform : sourceWaveforms[clip.assetId] {
                        let ink = crossfade == nil ? Color.primary.opacity(0.57) : waveformColor(clip, track: track)
                        ClipWaveform(source: source, clip: clip, crossfade: crossfade, ink: ink).equatable()
                    } else {
                        Spacer(minLength: 0)
                    }
                }
            }
            .frame(width: width, height: rowHeight, alignment: .topLeading)
            .background {
                if crossfade == nil { trackBackground.opacity(0.35) }
            }
            .overlay {
                if crossfade == nil { tint.opacity(0.16).allowsHitTesting(false) }
            }
            .overlay(alignment: .topLeading) {
                if clip.repeat != nil { loopIndicators(clip, track: track, grid: grid) }
            }
            .clipShape(shape)
            .contentShape(shape)
        }
        .buttonStyle(.plain)
#if os(iOS)
        .simultaneousGesture(TapGesture(count: 2).onEnded { showLowerEditor(for: clip, track: track.id, fit: true) })
#endif
        .contextMenu { clipContextMenu(clip, on: track.id) }
        .onHover { hovered in
            if hovered { hoveredClip = clip.id }
            else if hoveredClip == clip.id { hoveredClip = nil }
        }
        return SoundDeskLiveView {
            let selected = clipSelected(clip.id)
            button
                .overlay {
                    if crossfade == nil {
                        shape.strokeBorder(ghost ?? (selected ? accent : tint.opacity(0.7)),
                                           style: StrokeStyle(lineWidth: selected || ghost != nil ? 2 : 1,
                                                              dash: ghost == nil ? [] : [4, 3]))
                    }
                }
                .opacity(ghost != nil ? 0.75 : clip.muted == true || mutedTracks.contains(track.id) ? 0.55 : 1)
                .accessibilityAddTraits(selected ? .isSelected : [])
                .background(alignment: .top) {
                    if crossfade == nil {
                        // Keep the grid out of the title even when the clip is dimmed.
                        trackBackground.frame(height: titleHeight)
                    }
                }
                .clipShape(shape)
                .help(clip.name)
                .accessibilityLabel(clip.name)
                .accessibilityValue(clip.repeat == nil
                    ? Text("\(currentProject.seconds(clip.lengthFrames), specifier: "%.2f") seconds")
                    : Text("\(currentProject.seconds(clip.lengthFrames), specifier: "%.2f") seconds, looped"))
                .accessibilityAddTraits(selected ? .isSelected : [])
#if WORKFLOW_EVIDENCE
                .onChange(of: selected, initial: true) { _, highlighted in
                    guard workflowScenario?.timelineSelection == true else { return }
                    if highlighted { displaySnapshot.workflowHighlightedClips.insert(clip.id) }
                    else { displaySnapshot.workflowHighlightedClips.remove(clip.id) }
                }
#endif
        }
    }

    private func loopIndicators(_ clip: SoundDeskProject.Clip, track: SoundDeskProject.Row,
                                grid: TimelineGrid) -> some View {
        let framesPerPoint = Double(currentProject.sampleRateHz) / grid.scale
        let clipX = Double(clip.startFrame) / framesPerPoint
        let start = max(clipX, grid.offset)
        let end = max(start, min(Double(clip.endFrame) / framesPerPoint, grid.offset + grid.viewport))
        let visible = (start * framesPerPoint)..<(end * framesPerPoint)
        let pattern = track.icon == "pianokeys" || track.icon == "square.grid.3x3"
        return Canvas { context, size in
            for frame in currentProject.clock.repeatBoundaries(for: clip, pattern: pattern,
                                                               visible: visible, framesPerPoint: framesPerPoint) {
                let x = frame / framesPerPoint - start
                context.fill(Path(CGRect(x: x - 0.5, y: 0, width: 1, height: size.height)),
                             with: .color(.primary.opacity(0.25)))
            }
        }
        .frame(width: end - start)
        .offset(x: start - clipX)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func patternMarks(_ pattern: ClipPattern, clip: SoundDeskProject.Clip, grid: TimelineGrid) -> some View {
        let clipX = currentProject.seconds(clip.startFrame) * grid.scale
        let start = max(clipX, grid.offset)
        let end = min(currentProject.seconds(clip.endFrame) * grid.scale, grid.offset + grid.viewport)
        let framesPerPoint = Double(currentProject.sampleRateHz) / grid.scale
        return Color.clear.overlay(alignment: .leading) {
            if end > start {
                Canvas { context, size in
                    for mark in pattern.marks(clip: clip, clock: currentProject.clock,
                                              visible: (start * framesPerPoint)..<(end * framesPerPoint),
                                              framesPerPoint: framesPerPoint) {
                        let x = mark.startFrame / framesPerPoint - start
                        let right = mark.endFrame / framesPerPoint - start
                        let y = min(size.height - 2, size.height * (1 - mark.rowFraction))
                        context.fill(Path(CGRect(x: x, y: y, width: max(1, right - x), height: 2)),
                                     with: .color(.primary.opacity(0.7)))
                    }
                }
                .frame(width: end - start)
                .clipped()
                .offset(x: start - clipX)
            }
        }
        .accessibilityHidden(true)
    }

    private var masterRow: some View {
        HStack(spacing: meterSpacing) {
            Button {
                selectMixerChannel(nil)
            } label: {
                HStack(spacing: meterSpacing) {
                    Image(systemName: "speaker.wave.2").foregroundStyle(.secondary).frame(width: 18)
                    Text("Master").font(.system(size: 13, weight: .semibold))
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Select Master")
            .accessibilityAddTraits(mixerMasterSelected ? .isSelected : [])
            Spacer()
            TrackKnob(kind: .gain, trackName: "Master", accent: accent,
                              railColor: levelRailColor, value: Binding(
                get: { masterGain ?? project.master.gainDb },
                set: { masterGain = $0 }
            )) { submitAudio(playback.setMasterGain($0)) }
            .allowsHitTesting(!historyPending && !recordingBusy)
            SoundDeskLiveView {
                stereoMeter(rowHeight: masterHeight, trackName: "Master", levels: playbackReadings.master)
            }
        }
        .padding(.leading, 16)
        .padding(.trailing, meterInset)
        .frame(width: headerWidth, height: masterHeight)
        .background {
            if (installedEffectTarget ?? catalogUnitTarget) == CatalogUnitTarget(row: nil) {
                accent.opacity(0.25)
            } else if mixerMasterSelected {
                selectedTrackHeaderFill
            }
        }
        .overlay(alignment: .trailing) {
            Rectangle().fill(trackBorder).frame(width: 1).allowsHitTesting(false)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background {
            HStack(spacing: 0) {
                trackBackground.frame(width: headerWidth)
                if mixerMasterSelected {
                    laneBackground.overlay { selectedTrackLaneFill }
                } else {
                    trackBackground
                }
            }
            .contentShape(Rectangle())
            .onTapGesture { selectMixerChannel(nil) }
        }
    }

    private var timecode: String {
        let rate = UInt64(currentProject.sampleRateHz)
        let seconds = playhead / rate
        let milliseconds = (playhead % rate) * 1000 / rate
        return String(format: "%02llu:%02llu.%03llu", seconds / 60, seconds % 60, milliseconds)
    }

    private func requestTimingEdit(_ change: SoundDeskPlayback.TimingChange) {
        let canApply: Bool
        if case .catalogUnits = change { canApply = true } else { canApply = !playing }
        guard !recordingBusy, audioReady, canApply, pendingClipEdit == nil, clipDrag == nil,
              pendingTrackMove == nil, trackDragSelection == nil, !historyPending else { return }
        if let pendingTimingEdit {
            queuedTiming = pendingTimingEdit.change == change ? nil : change
        } else {
            let preview = playback.previewTempo(change)
            if playback.changeTiming(change) {
                pendingTimingEdit = PendingTimingEdit(change: change, loop: loopRange, tempoPreview: preview)
            } else {
                submitAudio(false)
            }
        }
    }

    private func finishTimingEdit(_ reply: SoundDeskPlayback.TimingReply) {
        if let pendingEffectInsertion,
           reply.error != nil || pendingTimingEdit?.change == .catalogUnits(pendingEffectInsertion.request) {
            self.pendingEffectInsertion = nil
        }
        if let error = reply.error {
            playbackError = error
            queuedTiming = nil
        } else if let updated = reply.project {
            timingProject = updated
            modulationRevision &+= 1
            catalogAssets = updated.assets
            pruneArrangementSelection(in: updated)
            if case .catalogUnits? = pendingTimingEdit?.change { previewTracks = updated.tracks }
            if let transfer = pendingEffectTransfer { finishEffectTransfer(transfer, project: updated) }
            let clips = Dictionary(uniqueKeysWithValues: updated.tracks.map { ($0.id, $0.clips) })
            for index in previewTracks.indices {
                if let replacement = clips[previewTracks[index].id] {
                    previewTracks[index].clips = replacement
                }
            }
            editedPatterns.removeAll()
            if loopRange == pendingTimingEdit?.loop, let loop = updated.transport.loop,
               loop.startFrame < loop.endFrame {
                let range = loop.startFrame...loop.endFrame
                if range != loopRange {
                    loopRange = range
                    reflectedLoop = loopState
                }
            }
        }
        pendingEffectTransfer = nil
        pendingTimingEdit = nil
        if let queuedTiming {
            self.queuedTiming = nil
            requestTimingEdit(queuedTiming)
        }
    }

    private func finishEffectTransfer(_ transfer: PendingEffectTransfer, project: SoundDeskProject) {
        let target = transfer.target
        let ids = effectIDs(in: target, tracks: project.tracks, project: project)
        let transferredIDs = transfer.copying ? ids.filter { !transfer.originalIDs.contains($0) } : transfer.effects.map(\.id)
        if let row = target.row {
            setTrackSelection([row])
        } else {
            setTrackSelection([], master: true)
        }
        if let layer = target.owner {
            instrumentPage = .layer(layer)
        } else {
            savedLowerPane = LowerPane.effects.rawValue
            instrumentTrackEffectsTarget = true
        }
        if !transferredIDs.isEmpty {
            revealTransferredEffects = (.init(row: target.row, owner: target.owner), transferredIDs)
        }
    }

    private func updateTempoDrag(_ active: Bool) {
        tempoDragging = active
        if active, !tempoHistoryOpen {
            tempoHistoryOpen = playback.groupHistory(begin: true)
            submitAudio(tempoHistoryOpen)
        }
        finishTempoHistoryIfReady()
    }

    private func finishTempoHistoryIfReady() {
        if tempoHistoryOpen, !tempoDragging, pendingTimingEdit == nil, queuedTiming == nil,
           playback.groupHistory(begin: false) {
            tempoHistoryOpen = false
        }
    }

    private var projectReadout: some View {
        let modifiedLabel = "Unsaved changes"
        let status = if audioUnavailable { "Preview unavailable" }
            else if !audioReady { "Preparing project…" }
            else if let documentActivity { documentActivity }
            else if recordingFinalizing { "Finishing take…" }
            else if recordingBusy { "Recording" }
            else if pendingClipEdit?.command?.action == .bounce { "Bouncing audio…" }
            else if !sourceWarnings.isEmpty { "Source warnings" }
            else if projectModified { modifiedLabel }
            else { "Ready" }
        return VStack(alignment: .leading, spacing: 1) {
            Text(currentProject.name)
                .font(.system(size: 12, weight: .semibold))
            ZStack(alignment: .leading) {
                Text(modifiedLabel).hidden().accessibilityHidden(true)
                Text(status)
            }
            .font(.system(size: 10))
            .foregroundStyle(.secondary)
        }
        .lineLimit(1)
        .frame(maxWidth: 132, alignment: .leading)
        .layoutPriority(-1)
        .help(([currentProject.name] + sourceWarnings).joined(separator: "\n"))
        .contextMenu {
            Button("Memory Details…") { memoryDetailsVisible = true }.disabled(!canEditTimeline || !canTogglePanels)
        }
        .accessibilityElement(children: .combine)
    }

    private func canPerformTransport(_ action: TransportCommand) -> Bool {
        guard normalizationRequest == nil, playbackError == nil, !sourceOperationRunning || action == .panic else { return false }
        switch action {
        case .play: return playControlEnabled && pendingTimingEdit == nil
        case .stop: return recording || canStop || playhead != 0
        case .loop: return !recordingBusy && !historyPending
        case .metronome, .countIn: return true
        case .record: return recording ? !recordingFinalizing : canStartRecording
        case .panic: return audioReady
        }
    }

    private var loopControl: Binding<Bool> {
        Binding(get: { loopEnabled }, set: { value in
            if canPerformTransport(.loop) { loopEnabled = value }
        })
    }

    private var playControlEnabled: Bool {
        normalizationRequest == nil && playbackError == nil && audioReady
            && (pendingTimingEdit == nil || isEffectEditPending)
            && !arrangementDragging && pendingClipEdit?.command == nil
    }

    private func performTransport(_ action: TransportCommand) {
        guard canPerformTransport(action) else { return }
        switch action {
        case .play: submitAudio(playback.toggle())
        case .stop:
            if audioReady { submitAudio(playback.stop()) }
            else { seek(to: 0) }
        case .record: record()
        case .panic: playback.panicMIDI()
        default: break
        }
    }

#if os(iOS)
    private var historyButtons: some View {
        glassControls {
            Group {
                Button { requestHistory(redo: false) } label: {
                    transportIcon("arrow.uturn.backward", position: .leading)
                        .opacity(canUndo ? 1 : 0.35)
                }
                .accessibilityLabel("Undo").help("Undo").disabled(!canEditTracks || !canUndo)
                Button { requestHistory(redo: true) } label: {
                    transportIcon("arrow.uturn.forward", position: .trailing)
                        .opacity(canRedo ? 1 : 0.35)
                }
                .accessibilityLabel("Redo").help("Redo").disabled(!canEditTracks || !canRedo)
            }
            .buttonStyle(SteadyToolbarButtonStyle())
        }
    }

    @ViewBuilder private var projectControls: some View {
        if let actions = projectActions {
            ViewThatFits(in: .horizontal) {
                projectButtons(actions).fixedSize(horizontal: true, vertical: false)
                glassControls {
                    fileToolbarMenu(title: "File menu", content: actions.fileMenu)
                }
                .fixedSize(horizontal: true, vertical: false)
            }
        }
    }

    private func projectButtons(_ actions: ProjectToolbarActions) -> some View {
        glassControls {
            Group {
                Button(action: actions.new) { transportIcon("doc.badge.plus", position: .leading) }
                    .accessibilityLabel("New project").help("New project").disabled(!actions.canReplace)
                Button(action: actions.open) { transportIcon("folder") }
                    .accessibilityLabel("Open project").help("Open project").disabled(!actions.canReplace)
                Button(action: actions.save) { transportIcon("tray.and.arrow.down") }
                    .accessibilityLabel("Save project").help("Save project").disabled(!actions.canSave)
                Divider().frame(height: 18).padding(.horizontal, 1)
                fileToolbarMenu(title: "More File actions", content: actions.moreFileActions, position: .trailing)
            }
            .buttonStyle(SteadyToolbarButtonStyle())
        }
    }

    private func fileToolbarMenu(title: String, content: AnyView,
                                 position: GlassControlFace.Position = .middle) -> some View {
        Menu {
            content
        } label: {
            transportIcon("ellipsis", position: position)
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .menuOrder(.fixed)
        .accessibilityLabel(title)
        .help(title)
    }

    private struct SteadyToolbarButtonStyle: ButtonStyle {
        func makeBody(configuration: Configuration) -> some View {
            // The button still gates actions while its label keeps a steady appearance.
            configuration.label.environment(\.isEnabled, true)
        }
    }
#endif

    private var catalogToggle: some View {
        Button { catalogVisible.toggle() } label: {
            Image(systemName: "sidebar.left")
        }
        .buttonStyle(.plain)
        .help(catalogVisible ? "Hide Catalogs" : "Show Catalogs")
        .accessibilityLabel(catalogVisible ? "Hide Catalogs" : "Show Catalogs")
        .keyboardShortcut("s", modifiers: [.command, .control])
    }

    private var transportControls: some View {
        HStack(spacing: 10) {
            playbackButtons

            Divider().frame(height: 20)
            SoundDeskLiveView { positionReadout }
            Divider().frame(height: 20)
            timingToggles
            SoundDeskLiveView { timingReadout }
            Divider().frame(height: 20)
            workspaceButtons
        }
        .accessibilityElement(children: .contain)
    }

    private var playbackButtons: some View {
        glassControls {
            Button {
                performTransport(.play)
            } label: {
                transportIcon(playing || recording ? "pause.fill" : "play.fill", position: .leading)
            }
            .keyboardShortcut(.space, modifiers: [])
            .disabled(!playControlEnabled)
            .help(audioUnavailable ? "Playback unavailable" : "Play or pause (Space)")
            .accessibilityLabel(playing || recording ? "Pause" : "Play")
            .accessibilityValue(buffering ? "Preparing audio" : "")

            SoundDeskLiveView {
                Button {
                    performTransport(.stop)
                } label: {
                    transportIcon(playing || playhead == 0 ? "stop" : "backward.end")
                }
                .disabled(!canPerformTransport(.stop))
                .help("Stop or return to start")
                .accessibilityLabel("Stop")
            }

            Toggle(isOn: loopControl) {
                transportIcon("repeat", active: loopEnabled)
            }
            .toggleStyle(.button)
            .disabled(!canPerformTransport(.loop))
            .help("Toggle Loop (⌘L)")
            .accessibilityLabel("Loop")

            Button { performTransport(.record) } label: {
                Image(systemName: recording ? "record.circle.fill" : "circle")
                    .font(.system(size: 15, weight: .medium))
                    .modifier(GlassControlFace(active: recording, position: .trailing,
                                               selectedColor: AudioRecording.tint))
            }
            .disabled(!canPerformTransport(.record))
            .help(recording ? "Finish recording" : "Record from the armed or selected track")
            .accessibilityLabel(recording ? "Finish recording" : "Record")
        }
    }

    private var workspaceButtons: some View {
        glassControls {
            workspaceButton(.timeline, position: .leading)
            workspaceButton(.instrument, position: .middle)
            workspaceButton(.mixer, position: .middle)
            Divider().frame(height: 16).padding(.horizontal, 3)
            lowerPaneToggle(.editor, position: .middle)
            lowerPaneToggle(.effects, position: .trailing)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Workspace and Lower Pane")
    }

    private func switchWorkspace(_ view: Workspace) {
        guard workspace != view, !documentExclusive else { return }
        finishTrackRename()
        endFinderDrop()
        clipKeyboardScope = nil
        trackPanelFocus = nil
        midiNoteClipboardFocused = false
        keyboardFocus = nil
        cancelSelectionDrag()
        cancelClipDrag()
        cancelTrackDrag()
        cancelCatalogDrag()
        playback.auditionChord(nil, on: nil)
        if workspace == .timeline, timelineInspector == .clips { timelineInspector = nil }
        workspace = view
    }

    private func workspaceButton(_ view: Workspace, position: GlassControlFace.Position) -> some View {
        let active = workspace == view
        return Button { switchWorkspace(view) } label: {
            Group {
                if view == .instrument && !Self.hasInstrumentWorkspaceSymbol {
                    instrumentWorkspaceFallback
                } else {
                    Image(systemName: view.icon)
                        .font(.system(size: 15, weight: .medium))
                }
            }
            .modifier(GlassControlFace(active: active, position: position, neutralSelection: true))
            .background {
                if view == .instrument {
                    InstrumentTabDropProbe(area: instrumentTabDropArea)
                        .frame(width: GlassControlFace.width, height: GlassControlFace.height)
                }
            }
        }
        .disabled(documentExclusive)
        .help("Show \(view.title)")
        .accessibilityLabel(view.title)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    private var instrumentWorkspaceFallback: some View {
        ZStack {
            Path { path in
                path.move(to: CGPoint(x: 4.5, y: 2))
                path.addLine(to: CGPoint(x: 12.5, y: 2))
                path.addQuadCurve(to: CGPoint(x: 14.5, y: 4), control: CGPoint(x: 14.5, y: 2))
                path.addLine(to: CGPoint(x: 14.5, y: 10.5))
                path.addRoundedRect(in: CGRect(x: 1, y: 4.5, width: 11, height: 9.5),
                                    cornerSize: CGSize(width: 1.5, height: 1.5))
            }
            .stroke(style: StrokeStyle(lineWidth: 1.2, lineCap: .round, lineJoin: .round))
            Image(systemName: "pianokeys.inverse")
                .font(.system(size: 7.5, weight: .medium))
                .offset(x: -1.5, y: 1.25)
        }
        .frame(width: 16, height: 16)
        .accessibilityHidden(true)
    }

    private func lowerPaneToggle(_ pane: LowerPane, position: GlassControlFace.Position) -> some View {
        let active = lowerPane == pane
        let action = "\(active ? "Hide" : "Show") \(pane.title)"
        return Toggle(isOn: lowerPaneBinding(pane)) {
            Group {
                if pane == .editor {
                    editorToolbarIcon
                } else {
                    Image(systemName: EffectsLane.icon)
                }
            }
            .font(.system(size: 15, weight: .medium))
            .modifier(GlassControlFace(active: active, position: position, neutralSelection: true))
        }
        .toggleStyle(.button)
        .help(action)
        .accessibilityLabel(action)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    private var editorToolbarIcon: some View {
        Image(systemName: "waveform")
            .frame(width: 19, height: 16)
            .overlay(alignment: .bottomTrailing) {
                Circle().fill(.black).frame(width: 10, height: 10)
                    .offset(x: 2, y: 2)
                    .blendMode(.destinationOut)
            }
            .compositingGroup()
            .overlay(alignment: .bottomTrailing) {
                Image(systemName: "pencil")
                    .font(.system(size: 8, weight: .semibold))
                    .offset(x: 1, y: 1)
            }
    }

    private var timingToggles: some View {
        glassControls {
            Toggle(isOn: $metronomeEnabled) {
                transportIcon("metronome", active: metronomeEnabled, position: .leading)
            }
            .help("Metronome")
            .accessibilityLabel("Metronome")

            Toggle(isOn: $countInEnabled) {
                Text("123")
                    .font(.system(size: 10, weight: .semibold, design: .monospaced))
                    .modifier(GlassControlFace(active: countInEnabled, position: .trailing))
            }
            .help("Count-in for recording (\(countInBars.label))")
            .accessibilityLabel("Count-in")
        }
        .toggleStyle(.button)
    }

    private var positionReadout: some View {
        pairedReadout {
            HStack(spacing: 0) {
                elapsedReadout("Hours", seconds: 3600) { seconds, _ in
                    String(format: "%02llu", seconds / 3600)
                }
                Text(":").accessibilityHidden(true)
                elapsedReadout("Minutes", seconds: 60) { seconds, _ in
                    String(format: "%02llu", seconds / 60 % 60)
                }
                Text(":").accessibilityHidden(true)
                elapsedReadout("Seconds", seconds: 1) { seconds, milliseconds in
                    String(format: "%02llu.%03llu", seconds % 60, milliseconds)
                }
            }
        } second: {
            HStack(spacing: 0) {
                musicalReadout(bars: true)
                Text(".").accessibilityHidden(true)
                musicalReadout(bars: false)
            }
        }
    }

    private func elapsedReadout(_ label: String, seconds: Double,
                                format: @escaping (UInt64, UInt64) -> String) -> some View {
        let rate = UInt64(currentProject.sampleRateHz)
        return TransportReadout(label: label, value: playhead, shiftHeld: shiftHeld) { frame in
            format(frame / rate, (frame % rate) * 1000 / rate)
        } adjusted: { frame, units in
            currentProject.clock.boundedFrame(Double(frame) + units.rounded(.towardZero) * seconds * Double(rate),
                                               within: 0...UInt64.max, scale: 1, snap: false)
        } update: { seek(to: $0) }
    }

    private func musicalReadout(bars: Bool) -> some View {
        let clock = displayClock
        return TransportReadout(label: bars ? "Bar" : "Beat", value: playhead, shiftHeld: shiftHeld) { frame in
            let position = clock.position(at: frame)
            return bars ? String(format: "%04.0f", position.bar) : String(format: "%02.0f", position.beat)
        } adjusted: { frame, units in
            clock.shifted(frame, by: units.rounded(.towardZero), bars: bars)
        } update: { seek(to: $0) }
    }

    private var timingReadout: some View {
        let clock = currentProject.clock
        let timing = clock.timing(at: playhead)
        return pairedReadout {
            HStack(spacing: 0) {
                signatureReadout(timing.signature, numerator: true)
                Text("/").accessibilityHidden(true)
                signatureReadout(timing.signature, numerator: false)
            }
            .disabled(pendingTimingEdit != nil && !isEffectEditPending)
        } second: {
            tempoReadout(timing.bpm, anchor: clock.timingAnchor(at: playhead, isTempo: true))
        }
        .disabled(!audioReady || playing || historyPending || pendingClipEdit != nil || clipDrag != nil)
    }

    private struct TempoValue: Equatable {
        var bpm: Double
        let anchor: UInt64
    }

    private struct SignatureValue: Equatable {
        let signature: SoundDeskProject.Signature
        let anchor: UInt64
    }

    private func tempoReadout(_ bpm: Double, anchor: UInt64) -> some View {
        let pending = queuedTiming ?? pendingTimingEdit?.change
        let display = if case .tempo(anchor, let pendingBpm)? = pending { pendingBpm } else { bpm }
        return TransportReadout(label: "Tempo", value: TempoValue(bpm: display, anchor: anchor), shiftHeld: shiftHeld,
                               dragLimits: { TimingReadout.tempoLimits(from: $0.bpm) },
                               editor: .init(text: { String(Float($0.bpm)) }, parse: { text in
            guard let value = Float(text), value.isFinite, value > 0 else { return nil }
            return TempoValue(bpm: Double(value), anchor: anchor)
        }, invalidMessage: "Tempo must be a positive finite BPM value.")) { value in
            value.bpm.formatted(.number.precision(.fractionLength(0...6)).grouping(.never)) + " BPM"
        } adjusted: { value, units in
            TempoValue(bpm: TimingReadout.tempo(from: value.bpm, units: units), anchor: value.anchor)
        } update: { value in
            requestTimingEdit(.tempo(value.anchor, value.bpm))
        } reportError: { playbackError = $0 } dragActivity: { updateTempoDrag($0) }
    }

    private func signatureReadout(_ signature: SoundDeskProject.Signature, numerator: Bool) -> some View {
        let anchor = currentProject.clock.timingAnchor(at: playhead, isTempo: false)
        let current = SignatureValue(signature: signature, anchor: anchor)
        let number: (SignatureValue) -> UInt16 = { numerator ? $0.signature.numerator : $0.signature.denominator }
        let replacement: (SignatureValue, UInt16) -> SignatureValue = { value, number in
            let revised = SoundDeskProject.Signature(numerator: numerator ? number : value.signature.numerator,
                                                    denominator: numerator ? value.signature.denominator : number)
            return SignatureValue(signature: revised, anchor: value.anchor)
        }
        return TransportReadout(label: numerator ? "Time signature numerator" : "Time signature denominator",
                               value: current,
                               pointsPerStep: 4, commitsOnRelease: true, cancellation: signatureCancellation,
                               editor: .init(text: { String(number($0)) }, parse: { text in
            guard let value = UInt16(text), value > 0 else { return nil }
            return replacement(current, value)
        }, invalidMessage: "Time signature numbers must be between 1 and 65535.")) { value in
            String(number(value))
        } adjusted: { value, units in
            replacement(value, TimingReadout.signatureNumber(from: number(value), numerator: numerator, units: units))
        } update: { value in
            guard !isEffectEditPending else { return }
            requestTimingEdit(.signature(value.anchor, value.signature))
        } reportError: { playbackError = $0 } previewChanged: { value in
            signaturePreview = value.map { ($0.anchor, $0.signature) }
        }
    }

    private func pairedReadout<First: View, Second: View>(
        @ViewBuilder _ first: () -> First, @ViewBuilder second: () -> Second
    ) -> some View {
        HStack(spacing: 6) {
            first()
            Divider().frame(height: 12)
            second()
        }
#if os(iOS)
        .font(.system(size: readoutFontSize, weight: .medium, design: .monospaced))
        .frame(minHeight: 24)
#else
        .font(.system(.subheadline, design: .monospaced).weight(.medium))
#endif
        .padding(.horizontal, 8)
        .background(.quaternary, in: .capsule)
        .fixedSize()
        .accessibilityElement(children: .contain)
    }

    private var mixerBankControls: some View {
        glassControls {
            toolbarPanelToggle("Return Tracks", icon: "arrow.turn.up.left", visible: $mixerReturnsVisible, position: .leading)
            toolbarPanelToggle("Master Track", icon: "speaker.wave.2", visible: $mixerMasterVisible, position: .trailing)
        }
        .toggleStyle(.button)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Mixer Banks")
    }

    private var timelinePanelControls: some View {
        glassControls {
            toolbarPanelToggle(Inspector.clips.rawValue, icon: Inspector.clips.icon,
                               visible: inspectorBinding(.clips), position: .leading)
            toolbarPanelToggle(Inspector.mixer.rawValue, icon: Inspector.mixer.icon,
                               visible: inspectorBinding(.mixer), position: .middle)
            Divider().frame(height: 16).padding(.horizontal, 3)
            toolbarPanelToggle("Return Tracks", icon: "arrow.turn.up.left", visible: $timelineReturnsVisible, position: .middle)
            toolbarPanelToggle("Master Track", icon: "speaker.wave.2", visible: $timelineMasterVisible, position: .trailing)
        }
        .toggleStyle(.button)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Timeline Panels")
    }

    private func toolbarPanelToggle(_ name: String, icon: String, visible: Binding<Bool>,
                                    position: GlassControlFace.Position) -> some View {
        let active = visible.wrappedValue
        return Toggle(isOn: visible) {
            toolbarPanelIcon(icon)
                .modifier(GlassControlFace(active: active, position: position, neutralSelection: true))
        }
        .disabled(!canTogglePanels)
        .help("\(active ? "Hide" : "Show") \(name)")
        .accessibilityLabel(name)
    }

    @ViewBuilder
    private func toolbarPanelIcon(_ icon: String) -> some View {
        if icon == Inspector.clips.icon && !Self.hasClipOptionsSymbol {
            ZStack(alignment: .bottomTrailing) {
                Image(systemName: "waveform").font(.system(size: 15, weight: .medium))
                    .frame(width: 20, height: 18, alignment: .topLeading)
                Circle().fill(.black).frame(width: 10, height: 10).blendMode(.destinationOut)
                Image(systemName: "gearshape.fill").font(.system(size: 8, weight: .semibold))
                    .frame(width: 10, height: 10)
            }
            .compositingGroup()
        } else {
            Image(systemName: icon).font(.system(size: 15, weight: .medium))
        }
    }

    private var displayControls: some View {
        let currentZoom = timelineScale
#if os(iOS)
        let railWidth: CGFloat? = 80
#else
        let railWidth: CGFloat? = nil
#endif
        return FitZoomControls(
            fitLabel: "Fit Arrangement", fitEnabled: !fittingArrangement, accent: accent,
            vertical: .init(value: $trackSize, range: WorkspaceZoom.trackHeightRange,
                            label: "Track height", increment: WorkspaceZoom.trackHeightStep,
                            pointerValue: WorkspaceZoom.trackHeightAtPointer),
            horizontal: .init(value: Binding(
                get: { log2(currentZoom) },
                set: {
                    setHorizontalZoom(pow(2, $0), anchor: viewportWidth / 2,
                                      scale: currentZoom, viewport: viewportWidth)
                }
            ), range: min(0, log2(currentZoom))...max(log2(3000), log2(currentZoom)), label: "Timeline zoom"),
            compact: viewportWidth < 660, railWidth: railWidth
        ) {
            playbackReadings.timelineFollow.suspend()
            pendingZoomOffset = nil
            fittingArrangement = true
            scrollPosition.scrollTo(x: 0)
        }
    }

    private func glassControls<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        HStack(spacing: 0, content: content)
            .buttonStyle(.plain)
            .glassEffect(.regular, in: .capsule)
    }

    private func transportIcon(_ systemImage: String, active: Bool = false,
                               position: GlassControlFace.Position = .middle) -> some View {
        Image(systemName: systemImage)
            .font(.system(size: 15, weight: .medium))
            .modifier(GlassControlFace(active: active, position: position))
    }

    private struct GlassControlFace: ViewModifier {
        static let width: CGFloat = 30
        static let height: CGFloat = 28

        enum Position { case leading, middle, trailing }

        let active: Bool
        let position: Position
        var neutralSelection = false
        var selectedColor: Color? = nil
        @Environment(\.colorScheme) private var colorScheme

        func body(content: Content) -> some View {
            let leadingRadius: CGFloat = position == .leading ? 16 : 0
            let trailingRadius: CGFloat = position == .trailing ? 16 : 0
            let activeBackground = selectedColor ?? (neutralSelection ? Color.primary.opacity(0.16) : SoundDeskWorkspace.timingGold)
            let foreground: Color = if neutralSelection {
                colorScheme == .dark ? .white : .black
            } else {
                active ? .white : .primary
            }
            return content
                .foregroundStyle(foreground)
                .frame(width: Self.width, height: Self.height)
                .background(active ? activeBackground : .clear, in: .capsule)
                .padding(.vertical, 2)
                .padding(.leading, position == .leading ? 2 : 1)
                .padding(.trailing, position == .trailing ? 2 : 1)
                .contentShape(.interaction, UnevenRoundedRectangle(
                    topLeadingRadius: leadingRadius, bottomLeadingRadius: leadingRadius,
                    bottomTrailingRadius: trailingRadius, topTrailingRadius: trailingRadius
                ))
        }
    }
}
