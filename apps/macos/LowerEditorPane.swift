import SwiftUI
import UniformTypeIdentifiers

extension EnvironmentValues {
    @Entry var editorFitRequest: Binding<UUID?> = .constant(nil)
}

/// Fit Clip and Timeline double-click share one request. Wait for the
/// target editor to have its layout before consuming it.
extension View {
    func onEditorViewportActivation(for clip: UUID?, request: Binding<UUID?>,
                                    attached: Binding<Bool>, ready: Bool = true, perform: @escaping (Bool) -> Void) -> some View {
        onChange(of: ready ? (clip != nil && request.wrappedValue == clip) : nil, initial: true) { _, fit in
            guard let fit, !attached.wrappedValue || fit else { return }
            attached.wrappedValue = true
            if fit { request.wrappedValue = nil }
            perform(fit)
        }
    }
}

struct EditorToolbar<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        HStack(spacing: 10, content: content)
            .font(.caption)
            .controlSize(.small)
            .padding(.horizontal, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(height: 36)
    }
}

@MainActor
struct BeatEditorRows {
    static let headerWidth: CGFloat = 228
    static let rowHeight: CGFloat = 32
    static let auditionWidth: CGFloat = 52
    static let headerInset: CGFloat = 6
    static let mixInset = headerInset + 2 * 22 + 1 + 3 * 4
        + 2 * CGFloat(TrackKnob.slotSize) + TrackHeaderMeter.width
    static let width = headerWidth + auditionWidth

    let selected: Set<UUID>
    let renaming: TrackNameEdit?
    let canReorder: Bool
    let editPending: Bool
    let press: (CGPoint) -> Void
    let select: (UUID, Bool) -> Void
    let beginReorder: ([UUID]) -> Void
    let endReorder: () -> Void
    let reorder: ([UUID], Int) -> Bool
    let gutterColor: Color
    let rail: Color
    let mixValue: (SoundDeskProject.Row.ID, TrackKnob.Kind, Double) -> Binding<Double>
    let liveMix: (SoundDeskProject.Row.ID, UUID, TrackKnob.Kind) -> EffectKnobEdit<Double>
    let commitMix: (SoundDeskProject.Row.ID, TrackKnob.Kind, Double) -> Void
    let levels: (UUID) -> SoundDeskPlayback.Levels
    let resetPeaks: (UUID) -> Void
    let rename: (UUID) -> Void
    let finishRename: (UUID, String?) -> Void
    let duplicate: (UUID) -> Void
    let delete: (UUID) -> Void
}

struct LowerEditorPane: View {
    typealias Clip = SoundDeskProject.Clip
    typealias Asset = SoundDeskProject.Asset
    typealias EditorEdit = TimelineClipPlacement.EditorEdit

    let track: SoundDeskProject.Track?
    let retainedAudioTrack: SoundDeskProject.Track?
    let clip: Clip?
    let asset: Asset?
    let selectedAudio: () -> [Clip]
    let clipOptions: () -> ClipInspector
    let analysisSource: ClipAnalysisSource
    let midiPatterns: [UUID: Asset.MIDI]
    let pianoViewport: PianoRoll.Viewport
    let accent: Color
    let background: Color
    let border: Color
    let headerBackground: Color
    let palette: SoundDeskTheme.Palette?
    let playhead: () -> UInt64
    let playing: Bool
    let clock: ProjectClock
    let sampleRate: UInt32
    let editable: Bool
    let showsClipOptions: Bool
    let optionHeld: Bool
    let commandHeld: Bool
    let editMIDIInput: (UUID, SoundDeskProject.Track.MIDIInput) -> Void
    let midiOptions: SoundDeskProject.Track.MIDIInput?
    let scales: [CatalogLibrary.Scale]
    let projectID: UUID?
    let editTrack: (TrackEdit) -> Void
    @Binding var auditionEnabled: Bool
    let audition: (SoundDeskPlayback.EditorAudition?) -> Void
    let releaseAudition: () -> Void
    let beatSample: (UUID, URL?, UUID?) -> Void
    let beatSampleTarget: UUID?
    let beatRowFrame: (UUID, CGRect?) -> Void
    let beatRows: BeatEditorRows
    let select: (Clip) -> Void
    let seek: (UInt64) -> Void
    @Binding var playheadDrag: EditorRuler.PlayheadDrag
    let close: () -> Void
    let edit: (EditorEdit) -> Void
    let editMIDI: ([TimelineClipPlacement.MIDIChanges]) -> Void
    let createMIDIGap: (TimelineClipPlacement.MIDIGap) -> Bool
    let previewMIDIDraw: (UUID, Asset.MIDI.Note) -> [Asset.MIDI.Note]?
    let pendingMIDINote: UUID?
    let transportPlaying: Bool
    let previewNotePitch: (MIDIPitchPreview?) -> Void
    let moveMIDINotes: ([TimelineClipPlacement.MIDIChanges], UUID?) -> Bool
    let audioViewport: AudioEditor.Viewport
    let beatViewport: BeatScrollViewport
    let clipControls: EditorClipControls
    let clipEditMenu: EditorEditMenu
    let beatClipLengthBounds: (UUID) -> ClosedRange<UInt64>?
    let keyboardFocus: FocusState<SoundDeskKeyboardFocus?>.Binding
    @Binding var midiNoteClipboardFocused: Bool
    @Binding var beatStrokeActive: Bool
    let beatStrokeCancellation: Int
    let pendingBeatSteps: [EditorEdit.Step]?
    @Binding var loopRange: ClosedRange<UInt64>
    @Binding var shiftHeld: Bool
    @Binding var loopEnabled: Bool
    let loopTint: Color
    let frameLimit: UInt64
    let audioCommand: (TimelineClipCommand, Clip) -> Void
    let canAudioCommand: (TimelineClipCommand, Clip) -> Bool
    let editorColumns: (Clip, Range<Int>, Double) -> SoundDeskPlayback.EditorColumns?
    let fadeWaveforms: (Clip, TimelineFadeGeometry, CGRect, [Clip], GraphicsContext) -> Void
    let analyzeAudio: (SoundDeskPlayback.AudioAnalysis) async -> SoundDeskPlayback.TransientReply?
    let reportError: (String) -> Void
    let clipColor: (Clip) -> Color
    let addSubtrack: () -> Void
    let mixSubtrack: (SoundDeskProject.Row.ID, Bool) -> Void
    @State private var editorFrame = CGRect.zero
    @State private var beatRowDrag: BeatRowDrag?

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Label(title, systemImage: track?.icon ?? "rectangle.bottomthird.inset.filled")
                    .font(.system(size: 12, weight: .semibold))
                if let track {
                    Divider().frame(height: 16)
                    Text(clip?.name ?? track.name).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer()
                if let track, track.kind == "midi", let midiOptions {
                    Menu("MIDI Input") {
                        MIDIInputChoices(options: midiOptions) {
                            editMIDIInput(track.id, $0)
                        }
                    }
                    .disabled(!editable)
                    .tint(.primary)
                }
                Button(action: close) { Image(systemName: "xmark") }
                    .buttonStyle(.borderless)
                    .tint(.primary)
                    .accessibilityLabel("Close Timeline Editor")
            }
            .controlSize(.small)
            .padding(.horizontal, 12)
            .frame(height: 34)
            Rectangle().fill(border).frame(height: 1)
            Group {
                if let track, track.kind == "midi" {
                    PianoRoll(track: track, activeClip: clip, patterns: midiPatterns, clock: clock,
                                      sampleRate: sampleRate, playhead: playhead, playing: playing, accent: accent, border: border,
                                      headerBackground: headerBackground, palette: palette,
                                      loopRange: $loopRange, shiftHeld: $shiftHeld, loopEnabled: $loopEnabled,
                                      loopTint: loopTint, frameLimit: frameLimit, seek: seek, playheadDrag: $playheadDrag,
                                      editable: editable, optionHeld: optionHeld, commandHeld: commandHeld,
                                      savedViewport: pianoViewport, edit: editMIDI, createGap: createMIDIGap,
                                      previewDraw: previewMIDIDraw, pendingNote: pendingMIDINote,
                                      transportPlaying: transportPlaying, previewNotePitch: previewNotePitch,
                                      moveNotes: moveMIDINotes,
                                      clipControls: clipControls, keyboardFocus: keyboardFocus,
                                      noteClipboardFocused: $midiNoteClipboardFocused,
                                      clipCommand: audioCommand, canClipCommand: canAudioCommand,
                                      selectClip: select, clipColor: clipColor, scales: scales, projectID: projectID,
                                      options: midiOptions,
                                      editScale: { editTrack(.init(operation: .midiScale, trackId: track.id, midiInput: $0)) },
                                      auditionEnabled: $auditionEnabled,
                                      audition: audition, releaseAudition: releaseAudition, reportError: reportError)
                } else {
                    nonMIDIEditor
                        .focusable()
                        .focusEffectDisabled()
                        .focused(keyboardFocus, equals: .editor)
                        .background {
                            WorkspaceZoomInput(primaryClick: { point in
                                guard !SoundDeskInput.editingText, beatRows.renaming == nil else { return }
                                keyboardFocus.wrappedValue = .editor
                                if track?.kind == "beat" {
                                    beatRows.press(CGPoint(x: editorFrame.minX + point.x, y: editorFrame.minY + point.y))
                                }
                            }) { _, _ in false }
                        }
                        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { editorFrame = $0 }
                }
            }
        }
        .defaultFocus(keyboardFocus, .editor)
        .onKeyPress(.escape) { playheadDrag.cancel() ? .handled : .ignored }
        .background(background)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Timeline Editor")
    }

    @ViewBuilder private var nonMIDIEditor: some View {
        if let track, let clip, let pattern = asset?.beatPattern?.pattern {
            BeatGrid(track: track, clip: clip, pattern: pattern, clock: clock, playhead: playhead, playing: playing,
                             accent: accent, background: background, border: border, headerBackground: headerBackground,
                             palette: palette, editable: editable, sampleRate: sampleRate, scrollViewport: beatViewport,
                             strokeActive: $beatStrokeActive, strokeCancellation: beatStrokeCancellation,
                             pendingBeatSteps: pendingBeatSteps,
                             loopRange: $loopRange, shiftHeld: $shiftHeld, loopEnabled: $loopEnabled,
                             loopTint: loopTint, frameLimit: frameLimit, seek: seek, playheadDrag: $playheadDrag,
                             edit: edit, clipEditMenu: clipEditMenu, clipControls: clipControls,
                             clipLengthBounds: { beatClipLengthBounds(clip.id) },
                             addSubtrack: addSubtrack, mixSubtrack: mixSubtrack,
                             editTrack: editTrack, audition: audition, beatSample: beatSample,
                             beatSampleTarget: beatSampleTarget, beatRowFrame: beatRowFrame, beatRows: beatRows,
                             rowDrag: $beatRowDrag, auditionHits: $auditionEnabled)
                .id(clip.id)
        } else if let track, track.kind == "beat" {
            emptyBeatEditor(track)
        } else {
            // Measure the open pane once, even before it has an audio owner.
            // The prompt owns no controls, viewport or waveform requests.
            GeometryReader { pane in
                if let audio = track ?? retainedAudioTrack, audio.kind == nil || audio.kind == "audio" {
                    audioEditor(audio, width: pane.size.width)
                        .opacity(track == nil ? 0 : 1)
                        .accessibilityHidden(track == nil)
                        .allowsHitTesting(track != nil)
                }
            }
            .overlay {
                if track == nil || (track?.kind != nil && track?.kind != "audio") { emptyPrompt }
            }
        }
    }

    private var emptyPrompt: some View {
        Text(track == nil ? "Select an audio, MIDI, or beat track" : "Select a pattern clip")
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var title: String {
        switch track?.kind {
        case "midi": "MIDI Editor"
        case "beat": "Beat Editor"
        case "audio": "Audio Editor"
        default: track == nil ? "Timeline Editor" : "Audio Editor"
        }
    }

    private func emptyBeatEditor(_ track: SoundDeskProject.Track) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            EditorToolbar { clipEditMenu }
            Rectangle().fill(border).frame(height: 1)
            HStack(spacing: 0) {
                EditorSidebarHeader(title: "Subtracks") {
                    Button("Add Subtrack", systemImage: "plus", action: addSubtrack)
                        .labelStyle(.iconOnly).disabled(!editable)
                }
                .frame(width: BeatEditorRows.headerWidth)
                Color.clear.frame(width: BeatEditorRows.auditionWidth)
            }
            .frame(height: TimelineRulerMetrics.height)
            .background(headerBackground)
            Rectangle().fill(border).frame(height: 1)
            ScrollView {
                BeatEditorRowBank(track: track, rows: beatRows, accent: accent, background: headerBackground,
                                          border: border, editable: editable, auditionEnabled: !playing,
                                          dropTarget: beatSampleTarget, rowFrame: beatRowFrame,
                                          editTrack: editTrack, mix: mixSubtrack, drag: $beatRowDrag) { id in
                    audition(.init(kind: .beat, track: track.id, subtrack: id, resolution: .sixteenth, transpose: 0))
                } sample: { id, url in
                    beatSample(id, url, nil)
                }
            }
            .frame(width: BeatEditorRows.width)
            .onDisappear { audition(nil) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func audioEditor(_ track: SoundDeskProject.Track, width: CGFloat) -> some View {
        AudioEditor(
            paneWidth: width, track: track, visible: self.track != nil, clip: clip, selectedAudio: selectedAudio, clipOptions: clipOptions,
            analysisSource: analysisSource, accent: accent, border: border,
            headerBackground: headerBackground, palette: palette, clock: clock, playhead: playhead, playing: playing,
            sampleRate: sampleRate, editable: editable, showsClipOptions: showsClipOptions,
            optionHeld: optionHeld, savedViewport: audioViewport, clipControls: clipControls,
            clipEditMenu: clipEditMenu,
            loopRange: $loopRange, shiftHeld: $shiftHeld, loopEnabled: $loopEnabled, loopTint: loopTint,
            frameLimit: frameLimit, select: select, seek: seek, playheadDrag: $playheadDrag,
            audioCommand: audioCommand, canAudioCommand: canAudioCommand,
            clipColor: clipColor, editorColumns: editorColumns, fadeWaveforms: fadeWaveforms, analyze: analyzeAudio
        )
        .id(track.id)
    }
}

struct MIDIInputChoices: View {
    typealias Input = SoundDeskProject.Track.MIDIInput

    let options: Input
    let edit: (Input) -> Void

    var body: some View {
        Picker("Channel", selection: Binding(get: { options.inputChannel }, set: { channel in
            guard channel != options.inputChannel else { return }
            var next = options
            next.inputChannel = channel
            edit(next)
        })) {
            Text("All Channels").tag(nil as Int?)
            ForEach(0..<16, id: \.self) { channel in
                Text("Channel \(channel + 1)").tag(Optional(channel))
            }
        }
        .pickerStyle(.menu)
        Picker("Monitor", selection: Binding(get: { options.monitor }, set: { mode in
            guard mode != options.monitor else { return }
            var next = options
            next.monitor = mode
            edit(next)
        })) {
            ForEach(Input.Monitor.allCases, id: \.self) { mode in
                Text(mode.label).tag(mode)
            }
        }
        .pickerStyle(.menu)
    }
}

/// Follow the focused clip without rebuilding the editor at the playhead rate.
struct EditorClipFocus<Content: View>: View {
    let clips: [SoundDeskProject.Clip]
    let selected: SoundDeskProject.Clip?
    let playhead: () -> UInt64
    @ViewBuilder let content: (SoundDeskProject.Clip?) -> Content
    @State private var following: UUID?

    var body: some View {
        content(selected ?? clips.first { $0.id == following } ?? clips.first)
            .background {
                if selected == nil && !clips.isEmpty {
                    SoundDeskLiveView {
                        let frame = playhead()
                        let id = clips.first { $0.startFrame <= frame && frame < $0.endFrame }?.id
                        Color.clear.onChange(of: id, initial: true) { _, id in following = id }
                    }
                    .allowsHitTesting(false)
                }
            }
    }
}

@MainActor @Observable
final class BeatScrollViewport {
    var zoom = 0.0
    var zoomLength: Double?
    var scale: Double?
    var pendingView: ProjectEditorViewport?
#if WORKFLOW_EVIDENCE || (os(iOS) && targetEnvironment(simulator))
    var workflowMove = 0
#endif
#if WORKFLOW_EVIDENCE
    var workflowObservedY: CGFloat?
    var workflowRevealFirstRow = 0
#endif

    private(set) var x: CGFloat = 0
    var y: CGFloat = 0
    private(set) var window = BeatHorizontalWindow(offset: 0)

    func scroll(to offset: CGFloat, scale: Double?) {
        self.scale = scale
        x = max(0, offset)
        let next = BeatHorizontalWindow(offset: x)
        if window != next { window = next }
    }
}

private struct BeatGrid: View {
    typealias Pattern = SoundDeskProject.Asset.BeatPattern.Pattern
    typealias EditorEdit = TimelineClipPlacement.EditorEdit
    typealias Resolution = SoundDeskProject.Asset.BeatPattern.Resolution
    private typealias StepID = BeatStepID
    private struct VerticalLayout: Equatable {
        let geometry: ScrollGeometry

        var limit: CGFloat { max(0, geometry.contentSize.height - geometry.containerSize.height) }
        var offset: CGFloat { min(limit, max(0, geometry.visibleRect.minY)) }
    }

    let track: SoundDeskProject.Track
    let clip: SoundDeskProject.Clip
    let pattern: Pattern
    let clock: ProjectClock
    let playhead: () -> UInt64
    let playing: Bool
    let accent: Color
    let background: Color
    let border: Color
    let headerBackground: Color
    let palette: SoundDeskTheme.Palette?
    let editable: Bool
    let sampleRate: UInt32
    @Bindable var scrollViewport: BeatScrollViewport
    @Binding var strokeActive: Bool
    let strokeCancellation: Int
    let pendingBeatSteps: [EditorEdit.Step]?
    @Binding var loopRange: ClosedRange<UInt64>
    @Binding var shiftHeld: Bool
    @Binding var loopEnabled: Bool
    let loopTint: Color
    let frameLimit: UInt64
    let seek: (UInt64) -> Void
    @Binding var playheadDrag: EditorRuler.PlayheadDrag
    let edit: (TimelineClipPlacement.EditorEdit) -> Void
    let clipEditMenu: EditorEditMenu
    let clipControls: EditorClipControls
    let clipLengthBounds: () -> ClosedRange<UInt64>?
    let addSubtrack: () -> Void
    let mixSubtrack: (SoundDeskProject.Row.ID, Bool) -> Void
    let editTrack: (TrackEdit) -> Void
    let audition: (SoundDeskPlayback.EditorAudition?) -> Void
    let beatSample: (UUID, URL?, UUID?) -> Void
    let beatSampleTarget: UUID?
    let beatRowFrame: (UUID, CGRect?) -> Void
    let beatRows: BeatEditorRows
    @Binding var rowDrag: BeatRowDrag?
    @Binding var auditionHits: Bool
    @State private var velocityMode = false
    @State private var editingStep: StepID?
    @State private var scroll = ScrollPosition(x: 0)
    @State private var verticalScroll = ScrollPosition()
    @State private var viewportAttached = false
    @State private var verticalRestore = BeatVerticalRestore()
    @State private var verticalLayout: VerticalLayout?
    @State private var playheadSignature: SoundDeskProject.Signature?
    @State private var stepStroke: StepStroke?
    @State private var beganStepGesture = false
    @State private var lengthOrigin: ClipDuration?
    @State private var lengthBounds: ClosedRange<UInt64>?
    @State private var lengthPreview: ClipDuration?
    @State private var lengthCancellation = 0
    @GestureState private var draggingSteps = false
    @Environment(\.editorFitRequest) private var fitRequest
    @Environment(\.appearsActive) private var appearsActive
    @Environment(\.self) private var environment
    private let rowWidth = BeatEditorRows.headerWidth
    private let rowHeight = BeatEditorRows.rowHeight
    private let fixedColumnsWidth = BeatEditorRows.width
    private let headerHeight = TimelineRulerMetrics.height
    private let tileInset: CGFloat = 1
    private var signature: SoundDeskProject.Signature { playheadSignature ?? clock.timing(at: clip.startFrame).signature }
    private var grid: BeatEditorGrid {
        let stepTicks = pattern.resolution.ticks
        return BeatEditorGrid(clip: clip, clock: clock, stepTicks: stepTicks,
                              count: Int(pattern.bars) * 3840 / stepTicks)
    }
    private var zoomRange: ClosedRange<Double> {
        min(0, scrollViewport.zoom)...max(5, scrollViewport.zoom)
    }
    private var draggingLength: Bool { lengthOrigin != nil }
    private var canEditSteps: Bool { editable && pendingBeatSteps == nil && !draggingLength }

    private struct StepStroke {
        var previous: CGPoint
        var changes: [StepID: EditorEdit.Step] = [:]
    }

    var body: some View {
        VStack(spacing: 0) {
            EditorToolbar {
                Picker("Step control", selection: $velocityMode) {
                    Text("On/Off").tag(false)
                    Text("Velocity").tag(true)
                }
                .pickerStyle(.segmented).labelsHidden().frame(width: 140, alignment: .leading)
                clipLengthReadout
                Picker("Resolution", selection: Binding(get: { pattern.resolution },
                         set: changeResolution)) {
                    ForEach(Resolution.allCases, id: \.self) { resolution in
                        Text(resolution.label(in: signature)).tag(resolution)
                    }
                }
                .fixedSize().tint(.primary).disabled(!editable || draggingLength)
                Divider().frame(height: 20)
                clipEditMenu
                Toggle(isOn: $auditionHits) { Label("Audition Hits", systemImage: "headphones") }
                    .toggleStyle(.button).labelStyle(.iconOnly).help("Audition Added Hits")
                Spacer(minLength: 4)
                Divider().frame(height: 20)
                FitZoomControls(
                    fitLabel: "Fit Clip", fitEnabled: true, accent: accent,
                    horizontal: .init(value: $scrollViewport.zoom, range: zoomRange, label: "Beat editor zoom")
                ) { fitRequest.wrappedValue = clip.id }
            }
            GeometryReader { geometry in
                let viewport = max(1, geometry.size.width - fixedColumnsWidth)
                let bodyHeight = max(0, geometry.size.height - headerHeight - PinnedHorizontalRail.height)
                let grid = grid
                let unzoomed = viewport / max(1, scrollViewport.zoomLength ?? grid.length)
                let ticksPerSecond = clock.referenceTick(frame: Double(sampleRate))
                let tickScale = scrollViewport.pendingView.map { $0.zoom / ticksPerSecond } ?? unzoomed * exp2(scrollViewport.zoom)
                let restoredX = scrollViewport.scale.map { scrollViewport.x / $0 * tickScale } ?? scrollViewport.x
                let contentWidth = max(viewport + restoredX, grid.length * tickScale)
                let rows = track.beat?.subtracks ?? []
                let rowIDs = rows.map(\.id)
                let drag = rowDrag?.preview(for: rowIDs)
                let saved = Dictionary(pattern.steps.map { (StepID(subtrack: $0.subtrackId, tick: $0.startTick), $0.velocity) },
                                       uniquingKeysWith: { first, _ in first })
                let steps = displayedSteps(saved)
                VStack(alignment: .leading, spacing: 0) {
                    HStack(spacing: 0) {
                        subtracksHeader
                        Color.clear.frame(width: BeatEditorRows.auditionWidth)
                        SoundDeskLiveView { beatRuler(viewport: viewport, tickScale: tickScale, beatGrid: grid) }
                    }
                    .frame(height: headerHeight)
                    .background(headerBackground)
                    .overlay(alignment: .bottom) { rowSeparator }

                    ScrollView(.vertical) {
                        HStack(alignment: .top, spacing: 0) {
                            BeatEditorRowBank(track: track, rows: beatRows, accent: accent, background: headerBackground,
                                                      border: border, editable: editable, auditionEnabled: !playing && !draggingLength,
                                                      dropTarget: beatSampleTarget, rowFrame: beatRowFrame, editTrack: editTrack,
                                                      mix: mixSubtrack, drag: $rowDrag) { id in
                                play(id, velocity: nil)
                            } sample: { id, url in
                                beatSample(id, url, nil)
                            }

                            ScrollView(.horizontal) {
                                SoundDeskLiveView {
                                    let points = scrollViewport.window.points(viewport: viewport)
                                    let cells = grid.cells(visible: points.lowerBound / tickScale..<points.upperBound / tickScale,
                                                           scale: tickScale)
                                    beatSteps(rows, cells: cells, scale: tickScale, contentWidth: contentWidth,
                                              steps: steps, grid: grid, drag: drag)
                                }
                                .frame(width: contentWidth, alignment: .leading)
                                .background {
                                    WorkspaceZoomInput(contextClick: { point in
                                        guard canEditSteps, drag == nil, !strokeActive,
                                              let id = step(at: point, rows: rowIDs, grid: grid, scale: tickScale) else { return false }
                                        guard steps[id] != nil else { return false }
                                        editingStep = id
                                        return true
                                    }) { _, _ in false }
                                }
                                .frame(minHeight: bodyHeight, alignment: .topLeading)
                                .highPriorityGesture(stepGesture(rows: rowIDs, grid: grid, scale: tickScale,
                                    viewport: CGSize(width: viewport, height: bodyHeight),
                                    steps: saved), including: canEditSteps && drag == nil ? .all : .none)
                            }
                            .frame(width: viewport)
                            .scrollIndicators(.hidden)
                            .modifier(EditorNavigation(position: $scroll, zoom: $scrollViewport.zoom, range: zoomRange,
                                rulerHeight: headerHeight, livePlayhead: {
                                    let frame = playhead()
                                    return .init(frame: frame, x: grid.tick(at: Double(frame)) * tickScale,
                                                 playing: playing && playheadDrag.preview == nil, looping: loopEnabled)
                                }))
                            .onScrollGeometryChange(for: ScrollGeometry.self) { $0 } action: { _, geometry in
                                guard viewportAttached else { return }
                                let limit = max(0, geometry.contentSize.width - geometry.containerSize.width)
                                scrollViewport.scroll(to: min(limit, geometry.visibleRect.minX), scale: tickScale)
                            }
                        }
                        .frame(minHeight: bodyHeight + scrollViewport.y, alignment: .topLeading)
                        .background { OverlayScrollers().accessibilityHidden(true) }
                    }
                    .frame(height: bodyHeight)
                    .scrollPosition($verticalScroll)
                    .onScrollGeometryChange(for: VerticalLayout.self) { VerticalLayout(geometry: $0) } action: { _, layout in
                        verticalLayout = layout
                        applyVerticalLayout(layout)
                    }
                    .onScrollPhaseChange { _, phase in
                        if phase == .interacting { verticalRestore.beginUserScroll() }
                    }
                    HStack(spacing: 0) {
                        Color.clear.frame(width: fixedColumnsWidth)
                        SoundDeskLiveView {
                            PinnedHorizontalRail(offset: scrollViewport.x, viewport: viewport,
                                                         contentWidth: contentWidth) {
                                guard drag == nil, !strokeActive else { return }
                                scroll.scrollTo(x: $0)
                            }
                            .frame(width: viewport)
                        }
                    }
                    .frame(height: PinnedHorizontalRail.height)
                }
                .frame(width: geometry.size.width, alignment: .leading)
                .background(alignment: .leading) {
                    Rectangle().fill(headerBackground).frame(width: fixedColumnsWidth)
                }
                .overlay(alignment: .leading) {
                    Rectangle().fill(border).frame(width: 1)
                        .offset(x: fixedColumnsWidth - 1).allowsHitTesting(false).accessibilityHidden(true)
                }
                .overlay(alignment: .topTrailing) {
                    SoundDeskLiveView {
                        let frame = playhead()
                        let x = grid.tick(at: Double(frame)) * tickScale - scrollViewport.x
                        Color.clear.overlay(alignment: .topLeading) {
                            if (0..<viewport).contains(x), frame < clip.endFrame {
                                beatPlayhead(x: x)
                            }
                        }
                        .onChange(of: playheadDrag.preview == nil ? clock.timing(at: frame).signature : nil,
                                  initial: true) { _, signature in
                            if let signature { playheadSignature = signature }
                        }
                    }
                    .frame(width: viewport, height: bodyHeight + headerHeight)
                    .clipped()
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                }
                .onEditorViewportActivation(for: clip.id, request: fitRequest, attached: $viewportAttached) { refit in
                    if refit {
                        scrollViewport.pendingView = nil
                        fit()
                    } else {
                        if scrollViewport.zoomLength == nil { scrollViewport.zoomLength = grid.length }
                        if scrollViewport.pendingView != nil {
                            scrollViewport.zoom = log2(tickScale / unzoomed)
                            scrollViewport.scroll(to: restoredX, scale: tickScale)
                            scrollViewport.pendingView = nil
                        }
                        scroll.scrollTo(x: restoredX)
                    }
                    verticalRestore.begin(at: scrollViewport.y)
                    if let verticalLayout { applyVerticalLayout(verticalLayout) }
                }
                .onChange(of: tickScale) { _, scale in
                    if viewportAttached { scrollViewport.scale = scale }
                }
#if WORKFLOW_EVIDENCE
                .onChange(of: scrollViewport.workflowRevealFirstRow) {
                    verticalRestore.begin(at: 0)
                    verticalScroll.scrollTo(y: 0)
                    if let verticalLayout { applyVerticalLayout(verticalLayout) }
                }
#endif
#if WORKFLOW_EVIDENCE || (os(iOS) && targetEnvironment(simulator))
                .onChange(of: scrollViewport.workflowMove) { _, _ in
                    scrollViewport.zoom += 1
                    scroll.scrollTo(x: scrollViewport.x + 90)
                    verticalScroll.scrollTo(y: scrollViewport.y + 48)
                }
#endif
            }
        }
        .onChange(of: draggingSteps) { _, active in
            if !active {
                beganStepGesture = false
                cancelStepStroke()
            }
        }
        .onChange(of: strokeCancellation) { _, _ in cancelStepStroke() }
        .onChange(of: clip.assetId) { _, _ in cancelStepStroke() }
        .onChange(of: clip) { _, _ in
            if draggingLength { lengthCancellation &+= 1 }
        }
        .onChange(of: scrollViewport.zoom) { _, _ in cancelStepStroke() }
        .onChange(of: signature) { _, _ in cancelStepStroke() }
        .onChange(of: velocityMode) { _, _ in cancelStepStroke() }
        .onChange(of: auditionHits) { _, enabled in if !enabled { audition(nil) } }
        .onChange(of: editable) { _, active in if !active { cancelStepStroke() } }
        .onChange(of: appearsActive) { _, active in if !active { cancelStepStroke() } }
        .onDisappear {
            viewportAttached = false
            verticalRestore.end()
            verticalLayout = nil
#if WORKFLOW_EVIDENCE
            scrollViewport.workflowObservedY = nil
#endif
            cancelStepStroke()
            setLengthDrag(nil)
            audition(nil)
        }
        .pointerStyle(velocityMode && strokeActive ? velocityPointer : nil)
    }

    private var subtracksHeader: some View {
        EditorSidebarHeader(title: "Subtracks") {
            Button(action: addSubtrack) {
                Image(systemName: "plus").font(.system(size: 13, weight: .medium))
                    .frame(width: 28, height: 24)
            }
            .buttonStyle(SoundDeskControlStyle())
            .help("Add Subtrack")
            .accessibilityLabel("Add Subtrack")
            .disabled(!editable)
        }
        .frame(width: rowWidth)
    }

    private var rowSeparator: some View {
        Rectangle().fill(border).frame(height: 1).allowsHitTesting(false)
    }

    private func fit() {
        scrollViewport.zoom = 0
        scrollViewport.zoomLength = grid.length
        // The grid includes the saved offset in its width. Drop that extra
        // space before SwiftUI lays out the fitted grid.
        scrollViewport.scroll(to: 0, scale: scrollViewport.scale)
        scroll = ScrollPosition(x: 0)
    }

    private func applyVerticalLayout(_ layout: VerticalLayout) {
#if WORKFLOW_EVIDENCE
        scrollViewport.workflowObservedY = layout.offset
#endif
        switch verticalRestore.update(offset: layout.offset, limit: layout.limit) {
        case .wait:
            break
        case .scrollTo(let target):
            verticalScroll = ScrollPosition(y: target)
        case .accept(let offset):
            if scrollViewport.y != offset { scrollViewport.y = offset }
        }
    }

    private func displayedSteps(_ saved: [StepID: UInt8]) -> [StepID: UInt8] {
        var displayed = saved
        if let pendingBeatSteps { displayed.apply(pendingBeatSteps) }
        if let stepStroke { displayed.apply(stepStroke.changes.values) }
        return displayed
    }

    private var clipLengthReadout: some View {
        let value = lengthOrigin ?? ClipDuration(frames: clip.lengthFrames, sampleRate: sampleRate,
                                                        bpm: clock.timing(at: 0).bpm, signature: signature)
        let frames = lengthPreview?.frames ?? value.frames
        return HStack(spacing: 6) {
            Text("Clip length")
            HStack(spacing: 0) {
                lengthField(value, bars: true)
                Text(".").foregroundStyle(.secondary).accessibilityHidden(true)
                lengthField(value, bars: false)
            }
            .font(.system(.caption, design: .monospaced).weight(.medium))
            .padding(.horizontal, 7)
            .background(.quaternary, in: .capsule)
            .help(String(format: "Clip length in bars and beats: %.6f seconds, %llu samples",
                         Double(frames) / Double(sampleRate), frames))
        }
        .fixedSize()
        .disabled(!editable)
    }

    private func lengthField(_ value: ClipDuration, bars: Bool) -> some View {
        TransportReadout(label: bars ? "Clip length in bars" : "Clip length in beats", value: value,
                        shiftHeld: shiftHeld, commitsOnRelease: true,
                        cancellation: clipControls.cancellation &+ lengthCancellation) { duration in
            (duration == value ? lengthPreview ?? duration : duration).text(bars: bars)
        } adjusted: { duration, units in
            guard let bounds = draggingLength ? lengthBounds : clipLengthBounds() else { return duration }
            return duration.shifted(by: units, bars: bars, within: bounds)
        } update: { duration in
            guard editable, pendingBeatSteps == nil, !strokeActive,
                  let edge = TimelineClipPlacement.Edge.beatLength(of: clip, to: duration.frames) else { return }
            clipControls.commit(.init(tracks: [], clips: [], edge: edge))
        } previewChanged: { lengthPreview = $0 } dragActivity: { setLengthDrag($0 ? value : nil) }
    }

    private func setLengthDrag(_ origin: ClipDuration?) {
        let active = origin != nil
        guard !active || (pendingBeatSteps == nil && !strokeActive) else { return }
        guard draggingLength != active else { return }
        lengthOrigin = origin
        clipControls.active = active
        lengthBounds = active ? clipLengthBounds() : nil
        if !active { lengthPreview = nil }
    }

    private func beatSteps(_ rows: [SoundDeskProject.Track.Beat.Subtrack], cells: [BeatEditorGrid.Cell],
                           scale: CGFloat, contentWidth: CGFloat, steps: [StepID: UInt8],
                           grid: BeatEditorGrid, drag: EffectStripDragPreview?) -> some View {
        let meter = signature
        return BeatReorderRows(ids: rows.map(\.id), motion: drag) { index, _ in
            let row = rows[index]
            ZStack(alignment: .topLeading) {
                stepTiles(row.id, cells: cells, scale: scale, steps: steps, signature: meter)
                ForEach(cells.filter { !$0.ghost }) { cell in
                    let id = StepID(subtrack: row.id, tick: UInt32(cell.tick))
                    let rect = tile(cell, row: 0, scale: scale, signature: meter)
                    stepButton(id, velocity: steps[id], size: rect.size, name: row.name)
                        .offset(x: rect.minX, y: rect.minY)
                }
                SoundDeskLiveView {
                    let frame = playhead()
                    if (clip.startFrame..<clip.endFrame).contains(frame),
                       let cell = cells.first(where: { $0.span.contains(grid.tick(at: Double(frame))) }) {
                        let rect = tile(cell, row: 0, scale: scale, signature: meter)
                        RoundedRectangle(cornerRadius: 3)
                            .strokeBorder(accent.opacity(0.75), lineWidth: 1)
                            .frame(width: rect.width, height: rect.height)
                            .offset(x: rect.minX, y: rect.minY)
                    }
                }
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
            .pointerStyle(velocityMode && editable ? velocityPointer : nil)
            .frame(width: contentWidth, height: rowHeight, alignment: .topLeading)
            .background {
                if drag != nil { background }
                if beatRows.selected.contains(row.id) { accent.opacity(0.08) }
            }
            .overlay(alignment: .bottom) { rowSeparator }
        }
    }

    private func beatPlayhead(x: CGFloat) -> some View {
        VStack(spacing: 0) {
            Image(systemName: "triangle.fill").font(.system(size: 9)).rotationEffect(.degrees(180))
            Rectangle().fill(accent.opacity(0.85)).frame(width: 1)
        }
        .foregroundStyle(accent)
        .frame(width: 10)
        .padding(.top, TimelineRulerMetrics.loopBandHeight)
        .offset(x: x + 0.5 - 5)
        .allowsHitTesting(false).accessibilityHidden(true)
    }

    private func beatRuler(viewport: Double, tickScale: Double, beatGrid: BeatEditorGrid) -> some View {
        let horizontalOffset = scrollViewport.x
        let sourceClock = ProjectClock(rate: sampleRate, signature: signature)
        let quarter = Double(ProjectClock.ticksPerQuarter)
        let sourceScale = tickScale * quarter * Double(sampleRate) / sourceClock.referenceFrame(tick: quarter)
        let scale = tickScale * Double(sampleRate) / beatGrid.displayFramesPerTick
        let ticks = sourceClock.ticks(scale: sourceScale, offset: horizontalOffset, width: viewport)
        let grid = TimelineGrid(clock: clock, scale: scale, offset: horizontalOffset, viewport: viewport,
                                palette: palette, ticks: ticks)
        return EditorRuler(label: "Beat ruler", grid: grid, clock: clock,
                                   framesPerPoint: Double(sampleRate) / scale, limit: frameLimit, border: border,
                                   loopRange: $loopRange, shiftHeld: $shiftHeld, loopEnabled: $loopEnabled,
                                   loopTint: loopTint, seek: seek, playheadDrag: $playheadDrag,
                                   projection: .init(point: { beatGrid.tick(at: Double($0)) * tickScale - horizontalOffset },
                                                     frame: { beatGrid.frame(at: ($0 + horizontalOffset) / tickScale) }))
    }

    private func play(_ row: UUID, velocity: UInt8?) {
        guard !playing else { return }
        audition(.init(kind: .beat, track: track.id, subtrack: row, resolution: pattern.resolution,
                       transpose: clip.transpose ?? 0, velocity: velocity))
    }

    private func stepButton(_ id: StepID, velocity: UInt8?, size: CGSize, name: String) -> some View {
        Button {
            guard canEditSteps, !strokeActive else { return }
            if velocityMode, velocity != nil { editingStep = id }
            else { setStep(id, velocity: velocity == nil ? 100 : nil) }
        } label: {
            Color.clear.frame(width: size.width, height: size.height).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!editable)
        .accessibilityLabel("\(name), step \(Int(id.tick) / pattern.resolution.ticks + 1)")
        .accessibilityValue(velocity.map { "Velocity \($0)" } ?? "Off")
        .accessibilityAction(named: "Edit Velocity") {
            if canEditSteps, velocity != nil { editingStep = id }
        }
        .overlay {
            if editingStep == id, let velocity {
                Color.clear.allowsHitTesting(false)
                    .popover(isPresented: Binding(get: { editingStep == id }, set: {
                        if !$0 && editingStep == id { editingStep = nil }
                    })) {
                        BeatValueField(kind: .velocity, value: velocity) { setStep(id, velocity: $0) }
                            .disabled(!editable || draggingLength)
                            .font(.caption)
                            .frame(width: 124)
                            .padding(8)
                    }
            }
        }
    }

    private var velocityPointer: PointerStyle {
        let cursor = SoundDeskCursor.resizeUpDown
        return TimelineClipEdgePointer.style(cursor)
    }

    private func stepTiles(_ row: UUID, cells: [BeatEditorGrid.Cell], scale: CGFloat, steps: [StepID: UInt8],
                           signature: SoundDeskProject.Signature) -> some View {
        let color = accent.resolve(in: environment)
        let luminance = 0.2126 * color.linearRed + 0.7152 * color.linearGreen + 0.0722 * color.linearBlue
        let enabledColor = velocityMode ? background.mix(with: accent, by: 0.5) : accent.opacity(0.92)
        return Canvas { context, _ in
            for cell in cells {
                let tick = cell.tick
                let id = StepID(subtrack: row, tick: UInt32(tick))
                let value = steps[id]
                let rect = tile(cell, row: 0, scale: scale, signature: signature)
                let opacity = cell.ghost ? 0.4 : 1.0
                let emptyColor = Color.primary.opacity(signature.hasBeatBoundary(at: tick) ? 0.12 : 0.065)
                context.fill(Path(roundedRect: rect, cornerRadius: 3),
                             with: .color((value == nil ? emptyColor : enabledColor).opacity(opacity)))
                if velocityMode, let value {
                    VelocityTile.paint(context, rect: rect, value: value, accent: accent,
                                       luminance: luminance, opacity: opacity)
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func step(at point: CGPoint, rows: [UUID], grid: BeatEditorGrid, scale: CGFloat) -> StepID? {
        guard point.x >= 0, point.y >= 0, point.y < CGFloat(rows.count) * rowHeight else { return nil }
        let row = Int(point.y / rowHeight)
        let cells = grid.cells(visible: point.x / scale..<(point.x + 1) / scale, scale: scale)
        guard let cell = cells.first(where: {
            !$0.ghost && tile($0, row: row, scale: scale, signature: signature).contains(point)
        }) else { return nil }
        return .init(subtrack: rows[row], tick: UInt32(cell.tick))
    }

    private func stepGesture(rows: [UUID], grid: BeatEditorGrid, scale: CGFloat, viewport: CGSize,
                             steps: [StepID: UInt8]) -> some Gesture {
        return DragGesture(minimumDistance: 0)
            .updating($draggingSteps) { _, active, _ in active = true }
            .onChanged { value in
                guard canEditSteps else { return }
                let visible = CGRect(origin: CGPoint(x: scrollViewport.x, y: scrollViewport.y), size: viewport)
                if !beganStepGesture {
                    beganStepGesture = true
                    let origin = value.startLocation
                    guard visible.contains(origin), step(at: origin, rows: rows, grid: grid, scale: scale) != nil else { return }
                    stepStroke = StepStroke(previous: origin)
                    strokeActive = true
                }
                traceSteps(to: value.location, rows: rows, grid: grid, scale: scale, visible: visible, saved: steps)
            }
            .onEnded { value in
                defer { cancelStepStroke(); beganStepGesture = false }
                guard canEditSteps, stepStroke != nil else { return }
                let visible = CGRect(origin: CGPoint(x: scrollViewport.x, y: scrollViewport.y), size: viewport)
                traceSteps(to: value.location, rows: rows, grid: grid, scale: scale, visible: visible, saved: steps)
                let changes = stepStroke?.changes.compactMap { id, change in
                    steps[id] == change.velocity ? nil : change
                } ?? []
                if !changes.isEmpty {
                    edit(.init(operation: .beatSteps, clip: clip.id, steps: changes))
                    if auditionHits, let first = changes.filter({ $0.velocity != nil }).min(by: { $0.tick < $1.tick }) {
                        play(first.id, velocity: first.velocity)
                    }
                }
            }
    }

    private func traceSteps(to end: CGPoint, rows: [UUID], grid: BeatEditorGrid, scale: CGFloat,
                            visible: CGRect, saved: [StepID: UInt8]) {
        guard var stroke = stepStroke, !rows.isEmpty else { return }
        let start = stroke.previous
        let left = max(visible.minX, min(start.x, end.x))
        let right = min(visible.maxX, max(start.x, end.x) + 0.01)
        if left < right {
            let cells = grid.cells(visible: left / scale..<right / scale, scale: scale).filter { !$0.ghost }
            let yRange = max(0, Int(floor(min(start.y, end.y) / rowHeight)))...max(0, Int(floor(max(start.y, end.y) / rowHeight)))
            for row in rows.indices.clamped(to: yRange.lowerBound..<(yRange.upperBound + 1)) {
                for cell in cells {
                    let id = StepID(subtrack: rows[row], tick: UInt32(cell.tick))
                    if !velocityMode && stroke.changes[id] != nil { continue }
                    let rect = tile(cell, row: row, scale: scale, signature: signature)
                    let bounds = rect.intersection(visible)
                    guard !bounds.isEmpty, let y = VelocityTile.exitY(from: start, to: end, in: bounds) else { continue }
                    let velocity: UInt8?
                    if velocityMode {
                        velocity = VelocityTile.velocity(at: y, in: rect)
                    } else {
                        velocity = saved[id] == nil ? 100 : nil
                    }
                    stroke.changes[id] = .init(id: id.subtrack, tick: id.tick, velocity: velocity)
                }
            }
        }
        stroke.previous = end
        stepStroke = stroke
    }

    private func tile(_ cell: BeatEditorGrid.Cell, row: Int, scale: CGFloat,
                      signature: SoundDeskProject.Signature) -> CGRect {
        let width = (cell.span.upperBound - cell.span.lowerBound) * scale
        let insets = tileInsets(tick: cell.tick, width: width, signature: signature)
        return CGRect(x: cell.span.lowerBound * scale + insets.leading, y: CGFloat(row) * rowHeight + insets.top,
                      width: width - insets.leading - insets.trailing, height: rowHeight - insets.top - insets.bottom)
    }

    private func tileInsets(tick: Int, width: CGFloat, signature: SoundDeskProject.Signature) -> EdgeInsets {
        let inset = min(tileInset, width / 4)
        let beatGap = min(2, (width - 2 * inset) / 4)
        return EdgeInsets(top: tileInset, leading: inset + (signature.hasBeatBoundary(at: tick) ? beatGap : 0),
                          bottom: tileInset,
                          trailing: inset + (signature.hasBeatBoundary(at: tick + pattern.resolution.ticks) ? beatGap : 0))
    }

    private func cancelStepStroke() {
        guard stepStroke != nil else { return }
        stepStroke = nil
        strokeActive = false
    }

    private func setStep(_ id: StepID, velocity: UInt8?) {
        guard canEditSteps else { return }
        edit(.init(operation: .beatStep, clip: clip.id, id: id.subtrack, tick: id.tick, velocity: velocity))
        if auditionHits, let velocity { play(id.subtrack, velocity: velocity) }
    }

    private func changeResolution(_ resolution: Resolution) {
        guard canEditSteps, !strokeActive, resolution != pattern.resolution else { return }
        edit(.init(operation: .beatGrid, clip: clip.id, bars: pattern.bars, resolution: resolution))
    }
}

private func visibleBeatRowFrame(_ geometry: GeometryProxy) -> CGRect {
    let frame = geometry.frame(in: .global)
    guard let viewport = geometry.bounds(of: .scrollView(axis: .vertical)) else { return frame }
    return frame.intersection(viewport.offsetBy(dx: frame.minX, dy: frame.minY))
}

private struct BeatRowDrag {
    let ids: [UUID]
    let motion: EffectStripDragPreview

    func preview(for ids: [UUID]) -> EffectStripDragPreview? {
        self.ids == ids ? motion : nil
    }
}

private struct BeatReorderRows<Content: View>: View {
    let ids: [UUID]
    let motion: EffectStripDragPreview?
    @ViewBuilder let row: (Int, Bool) -> Content
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let height = BeatEditorRows.rowHeight
        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(Array(ids.enumerated()), id: \.element) { index, _ in
                if motion?.scope?.offsetInMovingGroup(of: index) != nil {
                    Color.clear.frame(height: height).accessibilityHidden(true)
                } else {
                    row(index, false)
                        .frame(height: height)
                        .groupStripOffset(motion, index: index, axis: .vertical, animate: !reduceMotion)
                }
            }
        }
        .overlay(alignment: .topLeading) {
            // Keep moving rows visible when auto-scroll takes their original slots out of view.
            if let motion, let scope = motion.scope {
                ZStack(alignment: .topLeading) {
                    ForEach(scope.movingRows, id: \.self) { index in
                        let offset = scope.offset(forMovingRow: index, translation: motion.translation) ?? 0
                        row(index, true)
                            .frame(height: height)
                            .stripOffset(CGFloat(index) * height + offset, axis: .vertical, moving: true,
                                                 animate: !reduceMotion && !motion.held)
                    }
                }
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
        }
    }
}

private struct BeatEditorRowBank: View {
    let track: SoundDeskProject.Track
    let rows: BeatEditorRows
    let accent: Color
    let background: Color
    let border: Color
    let editable: Bool
    let auditionEnabled: Bool
    let dropTarget: UUID?
    let rowFrame: (UUID, CGRect?) -> Void
    let editTrack: (TrackEdit) -> Void
    let mix: (SoundDeskProject.Row.ID, Bool) -> Void
    @Binding var drag: BeatRowDrag?
    @State private var menuRow: UUID?
    let audition: (UUID) -> Void
    let sample: (UUID, URL) -> Void
    var body: some View {
        let subtracks = track.beat?.subtracks ?? []
        let ids = subtracks.map(\.id)
        let height = BeatEditorRows.rowHeight
        let layout = EffectStripDragLayout(widths: Array(repeating: height, count: ids.count), gap: 0)
        let motion = drag?.preview(for: ids)
        return BeatReorderRows(ids: ids, motion: motion) { index, lifted in
            let row = subtracks[index]
            let controls = BeatSubtrackControls(track: track, row: row, rows: rows, accent: accent, editable: editable,
                                                        dropTarget: dropTarget == row.id, editTrack: editTrack, mix: mix,
                                                        menuPresented: Binding(get: { menuRow == row.id }, set: { menuRow = $0 ? row.id : nil }),
                                                        sample: { sample(row.id, $0) })
            HStack(spacing: 0) {
                if lifted { controls }
                else {
                    controls.onGeometryChange(for: CGRect.self, of: visibleBeatRowFrame) { rowFrame(row.id, $0) }
                        .onDisappear { rowFrame(row.id, nil) }
                }
                BeatAudition(name: row.name, available: editable && auditionEnabled) { audition(row.id) }
            }
            .frame(height: height)
            .background {
                if motion != nil { background }
                if rows.selected.contains(row.id) { accent.opacity(0.14) }
            }
            .overlay(alignment: .bottom) { Rectangle().fill(border).frame(height: 1).allowsHitTesting(false) }
        }
        .frame(width: BeatEditorRows.width)
        .background {
            WorkspaceZoomInput(contextClick: { point in
                guard motion == nil, (0..<BeatEditorRows.headerWidth).contains(point.x), point.y >= 0 else { return false }
                let index = Int(point.y / height)
                guard ids.indices.contains(index) else { return false }
                menuRow = ids[index]
                return true
            }) { _, _ in false }
        }
        .effectStripMonitor(enabled: rows.canReorder, strips: ids, layout: layout, axis: .vertical,
            handle: CGRect(x: 0, y: 0, width: height, height: BeatEditorRows.headerWidth - BeatEditorRows.mixInset),
            scopeAtPress: { index, _ in
                .init(pressed: index, ids: ids, selection: rows.selected, layout: layout)
            }, click: rows.canReorder ? { id, modifiers, count in
                if count == 2 { rows.rename(id) }
                else { rows.select(id, !modifiers.intersection([.shift, .command]).isEmpty) }
            } : nil) { next in
                if let next, next.held, let scope = next.scope, drag?.motion.held != true {
                    rows.beginReorder(scope.movingRows.map { ids[$0] })
                } else if drag?.motion.held == true && next?.held != true {
                    rows.endReorder()
                }
                drag = next.map { .init(ids: ids, motion: $0) }
            } commit: { _, _, drop in
                guard let scope = drop.scope, let target = drop.target,
                      rows.reorder(scope.movingRows.map({ ids[$0] }), target) else {
                    drag = nil
                    return
                }
            }
        .onChange(of: ids) { _, _ in clearDrag() }
        .onChange(of: rows.canReorder) { _, available in
            if !available && drag?.motion.held == true { clearDrag() }
        }
        .onChange(of: rows.editPending) { _, pending in
            if !pending && drag?.motion.held == false { clearDrag() }
        }
        .onDisappear { clearDrag() }
    }

    private func clearDrag() {
        if drag?.motion.held == true { rows.endReorder() }
        drag = nil
    }
}

private struct BeatSubtrackControls: View {
    let track: SoundDeskProject.Track
    let row: SoundDeskProject.Track.Beat.Subtrack
    let rows: BeatEditorRows
    let accent: Color
    let editable: Bool
    let dropTarget: Bool
    let editTrack: (TrackEdit) -> Void
    let mix: (SoundDeskProject.Row.ID, Bool) -> Void
    @Binding var menuPresented: Bool
    let sample: (URL) -> Void

    var body: some View {
        let id = SoundDeskProject.Row.ID(track: track.id, subtrack: row.id)
        HStack(spacing: 4) {
            if let edit = rows.renaming, edit.matches(id, in: .beatEditor) {
                TrackNameEditor(edit: edit, fontSize: 12, finish: rows.finishRename)
                    .frame(maxWidth: .infinity)
                    .stripDragControl()
            } else {
                Text(row.name).lineLimit(1)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                    .help(row.name)
                    .accessibilityAddTraits(rows.selected.contains(row.id) ? .isSelected : [])
                    .accessibilityAction { rows.select(row.id, false) }
                    .accessibilityAction(named: "Rename") { rows.rename(row.id) }
#if !os(macOS)
                    .trackNameTaps(select: { rows.select(row.id, false) }, rename: { rows.rename(row.id) })
#endif
            }
            MixTogglePair(
                label: "Mute and Solo",
                leading: .init(symbol: "M", label: "Mute \(row.name)",
                               isOn: Binding(get: { row.muted }, set: { _ in mix(id, true) }),
                               fill: SoundDeskAccent.blueGrey.color.opacity(0.28), isSegment: true),
                trailing: .init(symbol: "S", label: "Solo \(row.name)",
                                isOn: Binding(get: { row.soloed }, set: { _ in mix(id, false) }),
                                fill: MixToggle.soloFill, isSegment: true)
            )
            .disabled(!editable)
            .stripDragControl()
            HStack(spacing: 4) {
                knob(.pan, id: id, fallback: row.instrument?.main?.pan ?? 0)
                knob(.gain, id: id, fallback: row.instrument?.main?.gainDb ?? 0)
            }
            .disabled(!editable)
            .stripDragControl()
            SoundDeskLiveView {
                TrackHeaderMeter(name: row.name, levels: rows.levels(row.id),
                                         height: BeatEditorRows.rowHeight - 8, rail: rows.rail) {
                    rows.resetPeaks(row.id)
                }
            }
            .stripDragControl()
        }
        .font(.caption).controlSize(.mini)
        .padding(.leading, BeatEditorRows.headerInset + TrackColorStrip.width)
        .padding(.trailing, BeatEditorRows.headerInset)
        .frame(width: BeatEditorRows.headerWidth, height: BeatEditorRows.rowHeight)
        .background(dropTarget ? accent.opacity(0.25) : .clear)
        .overlay(alignment: .leading) { TrackColorStrip(color: rows.gutterColor) }
        .contentShape(Rectangle())
        .accessibilityAction(named: "Subtrack Actions") { menuPresented = true }
        .popover(isPresented: $menuPresented) {
            VStack(alignment: .leading, spacing: 4) {
                menuButton("Rename") { rows.rename(row.id) }
                menuButton("Duplicate") { rows.duplicate(row.id) }
                Divider()
                BeatValueField(kind: .pitch, value: row.triggerPitch ?? 60) { pitch in
                    editTrack(.init(operation: .beatPitch, trackId: track.id, subtrackId: row.id, pitch: pitch))
                }
                Menu("Stops") {
                    ForEach(track.beat?.subtracks.filter { $0.id != row.id } ?? [], id: \.id) { target in
                        Toggle(target.name, isOn: Binding(get: { row.stops?.contains(target.id) == true }, set: { stops in
                            var targets = row.stops ?? []
                            targets.removeAll { $0 == target.id }
                            if stops { targets.append(target.id) }
                            editTrack(.init(operation: .beatStops, trackId: track.id, subtrackId: row.id, stops: targets))
                        }))
                    }
                }
                .fixedSize().menuStyle(.borderlessButton)
                .disabled((track.beat?.subtracks.count ?? 0) < 2)
                Divider()
                menuButton("Load Audio Sample…") { Task { await chooseSample() } }
                Divider()
                menuButton("Delete", role: .destructive) { rows.delete(row.id) }
            }
            .font(.caption)
            .disabled(!editable)
            .padding(8)
            .frame(width: 164)
        }
        .dropDestination(for: URL.self, isEnabled: editable) { urls, _ in
            if urls.count == 1, let url = urls.first, FinderDrop.supports(url) { sample(url) }
        }
    }

    private func menuButton(_ title: String, role: ButtonRole? = nil, action: @escaping () -> Void) -> some View {
        Button(role: role) {
            menuPresented = false
            action()
        } label: {
            Text(title).frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 4).frame(height: 22)
        }
        .buttonStyle(SoundDeskControlStyle(cornerRadius: 4, drawsSurface: false))
    }

    private func knob(_ kind: TrackKnob.Kind, id: SoundDeskProject.Row.ID, fallback: Double) -> some View {
        TrackKnob(kind: kind, trackName: row.name, accent: accent, railColor: rows.rail,
                          value: rows.mixValue(id, kind, fallback),
                          liveEdit: row.instrument?.output?.id.map { rows.liveMix(id, $0, kind) }) {
            rows.commitMix(id, kind, $0)
        }
    }

    private func chooseSample() async {
#if os(macOS)
        let panel = NSOpenPanel()
        panel.title = "Load Audio Sample"
        panel.allowedContentTypes = [.audio, .mpeg4Movie]
        if await panel.begin() == .OK, let url = panel.url { sample(url) }
#else
        if let url = await TouchFiles.choose([.audio, .mpeg4Movie]) { sample(url) }
#endif
    }
}

private struct BeatAudition: View {
    let name: String
    let available: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "play.fill")
                .font(.system(size: 8, weight: .medium))
                .frame(width: 16, height: 18)
        }
        .buttonStyle(SoundDeskControlStyle(cornerRadius: 3))
        .disabled(!available)
        .help("Audition \(name)")
        .accessibilityLabel("Audition \(name)")
        .frame(width: BeatEditorRows.auditionWidth)
    }
}

func timelineEditorOptionsWidth(in width: CGFloat) -> CGFloat {
    min(250, max(175, width * 0.30))
}

struct EditorSidebarHeader<Trailing: View>: View {
    let title: String
    @ViewBuilder let trailing: Trailing

    var body: some View {
        HStack {
            Text(title).font(.caption.weight(.semibold))
            Spacer()
            trailing
        }
        .padding(.horizontal, 8)
        .frame(height: TimelineRulerMetrics.height)
    }
}

struct EditorOptionsGroup<Content: View>: View {
    let title: String
    let background: Color
    let border: Color
    @ViewBuilder let content: Content

    @Environment(\.soundDeskThemePalette) private var palette
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 10)
        VStack(alignment: .leading, spacing: 0) {
            Text(title).fontWeight(.semibold).foregroundStyle(.secondary)
                .frame(height: 30, alignment: .leading)
                .accessibilityAddTraits(.isHeader)
            content
        }
        .padding(.horizontal, 8)
        .padding(.bottom, 3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(palette?.color("background") ?? background.mix(with: .black, by: colorScheme == .dark ? 0.12 : 0.05),
                    in: shape)
        .overlay { shape.strokeBorder(border.opacity(0.45)).allowsHitTesting(false) }
    }
}

struct EditorOptionRow<Content: View>: View {
    let title: String?
    let border: Color
    var labelWidth: CGFloat? = 68
    var labelEnabled = true
    @ViewBuilder let content: Content

    var body: some View {
        HStack(spacing: 8) {
            if let title {
                Text(title).lineLimit(1).minimumScaleFactor(0.8).frame(width: labelWidth, alignment: .leading)
                    .foregroundStyle(labelEnabled ? .primary : .secondary)
            }
            content.frame(maxWidth: .infinity, alignment: .leading)
        }
        .lineLimit(1)
        .minimumScaleFactor(0.75)
        .frame(minHeight: 30)
        .overlay(alignment: .top) {
            Rectangle().fill(border.opacity(0.55)).frame(height: 1).allowsHitTesting(false)
        }
    }
}

struct EditorOptionMenu<Value: Hashable>: View {
    struct Choice: Identifiable {
        let id: Value
        let name: String
    }

    let title: String
    let selection: Value
    let choices: [Choice]
    var allowsChoice: (Value) -> Bool = { _ in true }
    let change: (Value) -> Void
    var body: some View {
        Picker(title, selection: Binding(get: { selection }, set: { value in
            if value != selection && allowsChoice(value) { change(value) }
        })) {
            ForEach(choices.filter { $0.id == selection || allowsChoice($0.id) }) { choice in
                Text(choice.name).tag(choice.id)
            }
        }
        .labelsHidden()
        .pickerStyle(.menu)
        .buttonStyle(.borderless)
        .tint(.primary)
        .fixedSize()
        .frame(maxWidth: .infinity, alignment: .trailing)
    }
}
