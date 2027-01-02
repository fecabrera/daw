#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct AudioEditor: View {
    typealias Clip = SoundDeskProject.Clip
    typealias Edge = TimelineClipPlacement.Edge

    @Observable final class Viewport {
        var zoom = 0.0
        var zoomSpan: Double?
        var waveformZoom = 0.0
        var offset: CGFloat = 0
        var scale: Double?
        var pendingView: ProjectEditorViewport?
#if WORKFLOW_EVIDENCE || (os(iOS) && targetEnvironment(simulator))
        var workflowMove = 0
#endif
    }

    let paneWidth: CGFloat
    let track: SoundDeskProject.Track
    let visible: Bool
    let clip: Clip?
    let selectedAudio: () -> [Clip]
    let clipOptions: () -> ClipInspector
    let analysisSource: ClipAnalysisSource
    let accent: Color
    let border: Color
    let headerBackground: Color
    let palette: SoundDeskTheme.Palette?
    let clock: ProjectClock
    let playhead: () -> UInt64
    let playing: Bool
    let sampleRate: UInt32
    let editable: Bool
    let showsClipOptions: Bool
    let optionHeld: Bool
    @Bindable var savedViewport: Viewport
    let clipControls: EditorClipControls
    let clipEditMenu: EditorEditMenu
    @Binding var loopRange: ClosedRange<UInt64>
    @Binding var shiftHeld: Bool
    @Binding var loopEnabled: Bool
    let loopTint: Color
    let frameLimit: UInt64
    let select: (Clip) -> Void
    let seek: (UInt64) -> Void
    @Binding var playheadDrag: EditorRuler.PlayheadDrag
    let audioCommand: (TimelineClipCommand, Clip) -> Void
    let canAudioCommand: (TimelineClipCommand, Clip) -> Bool
    let clipColor: (Clip) -> Color
    let editorColumns: (Clip, Range<Int>, Double) -> SoundDeskPlayback.EditorColumns?
    let fadeWaveforms: (Clip, TimelineFadeGeometry, CGRect, [Clip], GraphicsContext) -> Void
    let analyze: (SoundDeskPlayback.AudioAnalysis) async -> SoundDeskPlayback.TransientReply?

    private var zoom: Double { savedViewport.zoom }
    private var zoomSpan: Double? { savedViewport.zoomSpan }
    private var waveformZoom: Double { savedViewport.waveformZoom }
    private var horizontalOffset: CGFloat { savedViewport.offset }
    @State private var showTransients = false
    @State private var transientDetails = false
    @State private var transients: (MarkerInput, SoundDeskPlayback.TransientReply)?
    private var transientReply: SoundDeskPlayback.TransientReply? { transients?.1 }
    @State private var viewportAttached = false
    @State private var scroll = ScrollPosition(x: 0)
    @State private var requestedOffset: CGFloat?
    @Environment(\.editorFitRequest) private var fitRequest
    @Environment(\.appearsActive) private var appearsActive
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowScenario) private var workflowScenario
#endif
    @GestureState private var pointerDown = false
    @State private var edgeDrag: EditorClipEdgeDrag?
    @State private var clipDrag = EditorClipGestures()
    @State private var gestureCancelled = false
    @State private var edgeSnap = TimelineSnapFeedback<Double>()
    @State private var hoveredClip: UUID?
    private static let viewportCoordinates = "Audio Editor waveform"
    private let rulerHeight = TimelineRulerMetrics.height
    private let titleHeight: CGFloat = 20
    private let waveformTop: CGFloat = 30
    private let clipCornerRadius: CGFloat = 5

    private struct MarkerInput: Equatable {
        let source: ClipAnalysisSource
        let visible: [Clip]
    }

    private var trackEnd: UInt64 { track.clips.map(\.endFrame).max() ?? 0 }
    private var trackLength: Double { Double(max(1, frameLimit, trackEnd)) }
    private var zoomRange: ClosedRange<Double> {
        min(0, zoom, log2((zoomSpan ?? trackLength) / trackLength))...max(10, zoom)
    }

    var body: some View {
        let panelWidth = showsClipOptions ? timelineEditorOptionsWidth(in: paneWidth) : 0
        let viewport = max(1, paneWidth - panelWidth - (showsClipOptions ? 1 : 0))
        VStack(spacing: 0) {
            toolbar(compact: paneWidth < 850)
            Rectangle().fill(border).frame(height: 1)
            HStack(spacing: 0) {
                if showsClipOptions {
                    GeometryReader { _ in clipOptions() }
                        .frame(width: panelWidth)
                    Rectangle().fill(border).frame(width: 1)
                }
                waveformViewport(viewport)
            }
        }
        .onChange(of: appearsActive) { _, active in if !active { _ = cancelInteraction() } }
        .onChange(of: editable) { _, active in if !active { _ = cancelInteraction() } }
        .onChange(of: clipControls.cancellation) { _, _ in _ = cancelInteraction() }
        .onChange(of: shiftHeld) { _, _ in updatePlacement() }
        .onChange(of: optionHeld) { _, _ in updatePlacement() }
        .onChange(of: pointerDown) { _, held in
            if !held {
                _ = cancelInteraction()
                gestureCancelled = false
            }
        }
        .onDisappear {
            viewportAttached = false
            requestedOffset = nil
            _ = cancelInteraction()
        }
        .sheet(isPresented: $transientDetails) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Transient Details").font(.headline)
                ScrollView {
                    Text(transientReply?.error ?? "Transient details are unavailable.")
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                Button("Close") { transientDetails = false }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
                    .frame(maxWidth: .infinity, alignment: .trailing)
            }
            .padding(20)
            .frame(width: 410, height: 230)
            .onExitCommand { transientDetails = false }
            .tint(accent)
        }
    }

    private func toolbar(compact: Bool) -> some View {
        EditorToolbar {
            clipEditMenu
            Divider().frame(height: 20)
            Toggle("Show transients", isOn: $showTransients).tint(.primary)
            if showTransients, transientReply == nil {
                ProgressView().controlSize(.small).accessibilityLabel("Analyzing transients")
            } else if showTransients, let error = transientReply?.error {
                Button("Details") { transientDetails = true }
                    .disabled(!editable)
                    .help(error)
                    .accessibilityLabel("Transient Details")
            }
            Divider().frame(height: 20)
            ForEach([TimelineClipCommand.split, .normalize, .reverse, .mute, .separate], id: \.self) { command in
                Button(command == .mute && clip?.muted == true ? "Enable" : command.label) {
                    if let clip { audioCommand(command, clip) }
                }
                .tint(.primary)
                .disabled(!editable || clip.map { !canAudioCommand(command, $0) } ?? true)
            }
            Spacer(minLength: 4)
            FitZoomControls(
                fitLabel: "Fit Clip", fitEnabled: clip != nil, accent: accent,
                vertical: .init(value: $savedViewport.waveformZoom, range: 0...3, label: "Waveform height"),
                horizontal: .init(value: $savedViewport.zoom, range: zoomRange, label: "Audio editor zoom"),
                compact: compact, fit: { fitRequest.wrappedValue = clip?.id }
            )
        }
    }

    private func waveformViewport(_ viewport: CGFloat) -> some View {
        GeometryReader { geometry in
            let window = audioWindow(viewport)
            let scale = window.scale
            let visible = CGFloat(window.offset)..<(CGFloat(window.offset) + viewport)
            let shown = clipDrag.preview?.clips ?? track.clips
            let end = max(frameLimit, trackEnd, clipDrag.preview?.clips.map(\.endFrame).max() ?? 0)
            // A shorter track still needs enough space to show the saved position.
            let width = max(viewport + window.offset, x(end, scale))
            let layouts = TimelineCrossfadeLayout.resolve(shown, pointsPerFrame: scale / Double(sampleRate))
            let clips = shown.filter {
                x($0.startFrame, scale) < visible.upperBound && x($0.endFrame, scale) > visible.lowerBound
            }
            let originalClips = track.clips.filter {
                edgeDrag?.clip.id == $0.id || clipDrag.movingClip == $0.id ||
                    (x($0.startFrame, scale) - 6 < visible.upperBound && x($0.endFrame, scale) + 6 > visible.lowerBound)
            }
            let grid = TimelineGrid(clock: clock, scale: scale, offset: window.offset,
                                    viewport: viewport, palette: palette)
            let input = self.visible && showTransients ? MarkerInput(source: analysisSource, visible: originalClips) : nil
            let markers = transients?.0 == input ? transientReply?.markers : nil
            VStack(spacing: 0) {
                EditorRuler(label: "Audio ruler", grid: grid, clock: clock,
                                    framesPerPoint: Double(sampleRate) / scale, limit: frameLimit, border: border,
                                    loopRange: $loopRange, shiftHeld: $shiftHeld, loopEnabled: $loopEnabled,
                                    loopTint: loopTint, seek: seek, playheadDrag: $playheadDrag)
                    .background(headerBackground)
                Rectangle().fill(border).frame(height: 1)
                ScrollView(.horizontal) {
                    let height = max(0, geometry.size.height - rulerHeight - 1)
                    ZStack(alignment: .topLeading) {
                        grid.lines(.lanes).frame(width: viewport).offset(x: window.offset).allowsHitTesting(false)
                        emptyWaveform(width: width, height: height, viewport: viewport, scale: scale)
                        ForEach(clips) { clip in
                            let left = x(clip.startFrame, scale)
                            let clipWidth = max(1, x(clip.endFrame, scale) - left)
                            audioClip(clip, width: clipWidth, height: height, scale: scale,
                                      visible: (visible.lowerBound - left)..<(visible.upperBound - left),
                                      hasCrossfade: layouts[clip.id] != nil,
                                      markers: markers?[clip.id.uuidString.lowercased()])
                                .offset(x: left)
                        }
                        fadeArtwork(shown, scale: scale, visible: visible, height: height)
                        if !layouts.isEmpty {
                            SoundDeskLiveView {
                                let selected = Set(layouts.keys.filter(clipControls.isSelected))
                                crossfadeChrome(shown, layouts: layouts, selectedIDs: selected,
                                                scale: scale, visible: visible, height: height)
                            }
                        }
                        ForEach(originalClips) { clip in
                            clipHitArea(clip, start: x(clip.startFrame, scale),
                                        width: Double(min(clip.firstCycleFrames, clip.lengthFrames)) / Double(sampleRate) * scale,
                                        height: height, scale: scale)
                        }
                        crossfadeHits(scale: scale, height: height, visible: visible)
                        ForEach(originalClips) { clip in
                            if editable {
                                clipEdges(clip, scale: scale, height: height)
                                if (!optionHeld || edgeDrag?.kind.isFade == true),
                                   hoveredClip == clip.id || self.clip?.id == clip.id || edgeDrag?.clip.id == clip.id {
                                    fadeHandles(clip, scale: scale, height: height)
                                }
                            }
                        }
                        if let marqueeRect = clipDrag.rectangle {
                            Rectangle().fill(accent.opacity(0.15))
                                .overlay { Rectangle().strokeBorder(accent, lineWidth: 1) }
                                .frame(width: marqueeRect.width, height: marqueeRect.height)
                                .offset(x: marqueeRect.minX, y: marqueeRect.minY)
                                .allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                    .frame(width: width, height: height, alignment: .topLeading)
                    .onContinuousHover { phase in
                        switch phase {
                        case .active(let point):
                            hoveredClip = clips.first {
                                (x($0.startFrame, scale)..<x($0.endFrame, scale)).contains(point.x)
                            }?.id
                        case .ended: hoveredClip = nil
                        }
                    }
                    .clipped()
                    .background { OverlayScrollers().accessibilityHidden(true) }
                }
                .coordinateSpace(.named(Self.viewportCoordinates))
                .modifier(EditorNavigation(position: scrollPosition(window), zoom: $savedViewport.zoom, range: zoomRange,
                    rulerHeight: rulerHeight + 1, navigationEnabled: self.visible,
                    verticalZoom: { savedViewport.waveformZoom = min(3, max(0, waveformZoom + log2($0))) },
                    livePlayhead: {
                        let frame = playhead()
                        return .init(frame: frame, x: x(frame, scale),
                                     playing: playing && !clipControls.active && playheadDrag.preview == nil,
                                     looping: loopEnabled)
                    }))
                .onScrollGeometryChange(for: ScrollGeometry.self) { $0 } action: { _, geometry in
                    guard self.visible, viewportAttached else { return }
                    let limit = max(0, geometry.contentSize.width - geometry.containerSize.width)
                    let offset = min(limit, max(0, geometry.visibleRect.minX))
                    // AppKit can report the old origin while installing a new window.
                    if let target = requestedOffset {
                        guard abs(target - offset) <= 0.5 else { return }
                        requestedOffset = nil
                    }
                    let moved = horizontalOffset != offset
                    savedViewport.offset = offset
                    savedViewport.scale = scale
                    if moved {
                        updatePlacement()
                        updateMarquee()
                    }
                }
                .background {
                    WorkspaceZoomInput(cancelGesture: cancelInteraction) { _, _ in false }
                }
            }
            .overlay(alignment: .topLeading) {
                SoundDeskLiveView {
                    let position = self.visible ? x(playhead(), scale) - window.offset : -1
                    let band = TimelineRulerMetrics.loopBandHeight
                    if (0..<viewport).contains(position) {
                        VStack(spacing: 0) {
                            Image(systemName: "triangle.fill").font(.system(size: 9)).rotationEffect(.degrees(180))
                            Rectangle().fill(accent.opacity(0.85)).frame(width: 1)
                        }
                        .foregroundStyle(accent)
                        .frame(width: 10, height: max(0, geometry.size.height - band))
                        .offset(x: position + 0.5 - 5, y: band)
                        .allowsHitTesting(false).accessibilityHidden(true)
                    }
                }
            }
            .clipped()
            .task(id: input) {
                guard !Task.isCancelled else { return }
                guard let input else {
                    if !showTransients, transients != nil { transients = nil }
                    return
                }
                guard transients?.0 != input || transientReply?.error != nil else { return }
                guard !input.visible.isEmpty else {
                    transients = (input, .init(markers: [:], error: nil))
                    return
                }
                if transients != nil { transients = nil }
                let reply = await analyze(.init(clips: input.visible.map(\.id)))
                guard !Task.isCancelled else { return }
                transients = (input, reply ?? .init(markers: [:], error: "Audio analysis could not start."))
            }
            .onEditorViewportActivation(for: clip?.id, request: fitRequest, attached: $viewportAttached,
                                        ready: self.visible && geometry.size.width > 0) { _ in
                savedViewport.zoomSpan = window.span
                savedViewport.zoom = window.zoom
                savedViewport.offset = window.offset
                savedViewport.scale = window.scale
                savedViewport.pendingView = nil
                requestedOffset = window.offset
                scroll.scrollTo(x: window.offset)
            }
            .onChange(of: scale) { _, scale in
                if self.visible && viewportAttached { savedViewport.scale = scale }
            }
#if WORKFLOW_EVIDENCE || (os(iOS) && targetEnvironment(simulator))
            .onChange(of: savedViewport.workflowMove) { _, _ in
                requestedOffset = nil
                savedViewport.zoom += 1
                savedViewport.waveformZoom = 1
                scroll.scrollTo(x: horizontalOffset + 90)
            }
#endif
        }
    }

    private func scrollPosition(_ window: AudioEditorWindow) -> Binding<ScrollPosition> {
        Binding(get: { viewportAttached ? scroll : ScrollPosition(x: window.offset) }, set: { position in
            // User navigation and playback follow supersede any initial scroll.
            requestedOffset = nil
            scroll = position
        })
    }

    private func audioWindow(_ viewport: CGFloat) -> AudioEditorWindow {
        let pending = savedViewport.pendingView
        let initialFit = !viewportAttached && zoomSpan == nil && pending == nil
        var fit: (start: UInt64, frames: UInt64)?
        if visible, let clip, initialFit || fitRequest.wrappedValue == clip.id {
            fit = (clip.startFrame, min(clip.lengthFrames, clip.firstCycleFrames))
#if WORKFLOW_EVIDENCE
            if workflowScenario?.fitAudioRepeat == true { fit = (clip.startFrame, clip.lengthFrames) }
#endif
        }
        return AudioEditorWindow(width: viewport, rate: Double(sampleRate), length: trackLength, span: zoomSpan,
                                 zoom: zoom, offset: horizontalOffset, previousScale: savedViewport.scale,
                                 pending: pending, fit: fit, attaching: !viewportAttached)
    }

    private func x(_ frame: UInt64, _ scale: Double) -> Double {
        Double(frame) / Double(sampleRate) * scale
    }

    private func audioClip(_ clip: SoundDeskProject.Clip, width: CGFloat, height: CGFloat, scale: Double,
                           visible: Range<CGFloat>, hasCrossfade: Bool,
                           markers: [SoundDeskPlayback.TransientReply.Marker]?) -> some View {
        let tint = clipColor(clip)
        let header = clipHeaderColor(tint)
        let moving = isMoving(clip)
        let framesPerPoint = Double(sampleRate) / scale
        let firstWidth = min(width, Double(clip.firstCycleFrames) / framesPerPoint)
        let shape = RoundedRectangle(cornerRadius: hasCrossfade ? 0 : clipCornerRadius, style: .circular)
        let panel = headerBackground
        let foreground = palette?.color("text") ?? .primary
        let columns = Int(floor(max(0, visible.lowerBound)))..<Int(ceil(min(width, visible.upperBound)))
        let window = WaveformCanvas.Window(source: analysisSource, clip: clip, columns: columns,
                                           framesPerPoint: framesPerPoint)
        return WaveformCanvas(window: self.visible ? window : nil, read: editorColumns) { source, context, size in
            let bounds = CGRect(origin: .zero, size: size)
            let top = min(waveformTop, size.height)
            let body = CGRect(x: 0, y: top, width: size.width, height: size.height - top)
            for (start, end, repeated) in [(CGFloat.zero, firstWidth, false), (firstWidth, width, true)] {
                let left = max(start, visible.lowerBound)
                let right = min(end, visible.upperBound)
                guard right > left else { continue }
                var layer = context
                layer.clip(to: Path(CGRect(x: start, y: 0, width: end - start, height: size.height)))
                layer.opacity = repeated ? 0.55 : 1
                layer.fill(Path(bounds), with: .color(panel.opacity(0.35)))
                layer.fill(Path(bounds), with: .color(tint.opacity(0.16)))
                if !hasCrossfade {
                    let title = CGRect(x: 0, y: 0, width: width, height: min(titleHeight, height))
                    let background = palette?.background ?? .soundDeskTextBackground
                    var titleLayer = layer
                    titleLayer.opacity = 1
                    titleLayer.fill(Path(title), with: .color(repeated ? header.mix(with: background, by: 0.45) : header))
                }
                if let source, body.height > 0 {
                    if source.channels.count == 2 {
                        let divider = CGRect(x: left, y: body.midY - 0.5, width: right - left, height: 1)
                        layer.fill(Path(divider), with: .color(header))
                    }
                    paintPeakColumns(source, clip: clip, in: layer, body: body, first: columns.lowerBound,
                                     visible: left..<right, ink: foreground.opacity(0.57))
                }
                if let markers {
                    let step = scale / Double(sampleRate)
                    var lines = Path()
                    var columns: Set<Int> = []
                    for marker in markers {
                        var x = Double(marker.frame) * step
                        let period = marker.period.map { Double($0) * step }
                        if let period, period > 0, x < left { x += ceil((left - x) / period) * period }
                        while x >= left && x < right {
                            let column = Int(x)
                            if columns.insert(column).inserted {
                                lines.move(to: CGPoint(x: Double(column) + 0.5, y: body.minY))
                                lines.addLine(to: CGPoint(x: Double(column) + 0.5, y: body.maxY))
                            }
                            guard let period, period > 0 else { break }
                            x += max(1, ceil(1 / period)) * period
                        }
                    }
                    layer.stroke(lines, with: .color(accent.opacity(0.62)), lineWidth: 1)
                }
            }
            let start = Double(clip.startFrame)
            let range = (start + visible.lowerBound * framesPerPoint)..<(start + visible.upperBound * framesPerPoint)
            for frame in clock.repeatBoundaries(for: clip, pattern: false, visible: range,
                                                framesPerPoint: framesPerPoint) {
                let line = CGRect(x: (frame - start) / framesPerPoint, y: 0, width: 1, height: size.height)
                context.fill(Path(line), with: .color(foreground.opacity(0.25)))
            }
        }
        .overlay {
            if !hasCrossfade {
                SoundDeskLiveView {
                    let highlighted = moving || clipControls.isSelected(clip.id)
                    shape.strokeBorder(highlighted ? accent : tint.opacity(0.7),
                                       style: .init(lineWidth: highlighted ? 2 : 1, dash: moving ? [4, 3] : []))
                }
                .allowsHitTesting(false)
            }
        }
        .overlay(alignment: .topLeading) {
            if !hasCrossfade {
                Text(clip.name).font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(foreground).lineLimit(1)
                    .padding(.leading, min(7, width / 4))
                    .frame(width: width, height: min(titleHeight, height), alignment: .leading)
                    .mask(alignment: .leading) {
                        HStack(spacing: 0) {
                            Color.white.frame(width: firstWidth)
                            Color.white.opacity(0.55).frame(width: width - firstWidth)
                        }
                    }
            }
        }
        .frame(width: width, height: height)
        .clipShape(shape)
        .opacity(moving ? 0.75 : clip.muted == true ? 0.55 : 1)
        .allowsHitTesting(false).accessibilityHidden(true)
    }

    private func clipHeaderColor(_ tint: Color) -> Color {
        headerBackground.mix(with: tint, by: 0.35)
    }

    private func isMoving(_ clip: Clip) -> Bool {
        guard let request = clipDrag.request, clipDrag.preview != nil else { return false }
        return request.clips.contains { $0.id == clip.id }
    }

    private struct WaveformCanvas: View {
        struct Window: Equatable {
            let source: ClipAnalysisSource
            let clip: Clip
            let columns: Range<Int>
            let framesPerPoint: Double
        }

        // Keep a single completed read per visible clip across selection and meter changes.
        private final class Cache {
            var last: (Window, SoundDeskPlayback.EditorColumns)?
        }

        let window: Window?
        let read: (Clip, Range<Int>, Double) -> SoundDeskPlayback.EditorColumns?
        let paint: (SoundDeskPlayback.EditorColumns?, GraphicsContext, CGSize) -> Void
        @State private var cache = Cache()
        @State private var retry = 0

        private func columns() -> SoundDeskPlayback.EditorColumns? {
            guard let window else { return nil }
            if let (key, result) = cache.last, key == window { return result }
            let result = read(window.clip, window.columns, window.framesPerPoint)
            if let result, !result.pending { cache.last = (window, result) }
            return result
        }

        var body: some View {
            let source = columns()
            Canvas { context, size in paint(source, context, size) }
                .task(id: source?.pending == true ? retry : nil) {
                    guard source?.pending == true else { return }
                    // Only retry while the visible disk preview is waiting for sample detail.
                    try? await Task.sleep(for: .milliseconds(50))
                    if !Task.isCancelled { retry &+= 1 }
                }
        }
    }

    private func paintPeakColumns(_ source: SoundDeskPlayback.EditorColumns, clip: Clip,
                                  in context: GraphicsContext, body: CGRect, first: Int, visible: Range<CGFloat>,
                                  ink: Color) {
        let magnification = Float(exp2(waveformZoom))
        let channelHeight = body.height / CGFloat(source.channels.count)
        let amplitude = channelHeight * 0.42
        for (channel, peaks) in source.channels.enumerated() where !peaks.isEmpty {
            let center = body.minY + (CGFloat(channel) + 0.5) * channelHeight
            var columns = Path()
            for column in Int(floor(visible.lowerBound))..<Int(ceil(visible.upperBound)) {
                let x = CGFloat(column)
                let peak = peaks[peaks.startIndex + column - first]
                let gain = SoundDeskWorkspace.edgeGain(clip, progress: x / body.width) * magnification
                let top = center - CGFloat(min(1, max(-1, peak.maximum * gain))) * amplitude
                let bottom = center - CGFloat(min(1, max(-1, peak.minimum * gain))) * amplitude
                if bottom > top {
                    columns.addRect(CGRect(x: x, y: top, width: 1, height: bottom - top))
                }
            }
            context.fill(columns, with: .color(ink))
        }
    }

    private func clipHitArea(_ clip: Clip, start: CGFloat, width: CGFloat, height: CGFloat,
                             scale: Double) -> some View {
        SoundDeskLiveView {
            Color.clear.frame(width: width, height: height).contentShape(Rectangle())
                .onTapGesture { select(clip) }
                .accessibilityLabel(clip.name)
                .accessibilityAddTraits(clipControls.isSelected(clip.id) ? [.isButton, .isSelected] : .isButton)
                .accessibilityAction { select(clip) }
        }
        .overlay(alignment: .top) {
            if editable {
                Color.clear.frame(width: width, height: min(titleHeight, height))
                    .contentShape(Rectangle())
                    .pointerStyle(TimelineClipEdgePointer.style(clipDrag.movingClip == nil ? .openHand : optionHeld ? .dragCopy : .closedHand))
                    .onTapGesture { select(clip) }
                    .gesture(moveGesture(clip, scale: scale))
                    .accessibilityHidden(true)
            }
        }
        .contextMenu { clipMenu(clip) }
        .offset(x: start)
    }

    private func emptyWaveform(width: CGFloat, height: CGFloat, viewport: CGFloat, scale: Double) -> some View {
        Color.clear.frame(width: width, height: height).contentShape(Rectangle())
            .gesture(SpatialTapGesture(coordinateSpace: .named(Self.viewportCoordinates)).onEnded { tap in
                guard editable, let point = emptyOrigin(tap.location, scale: scale) else { return }
                if !shiftHeld && !SoundDeskEvent.modifierFlags.contains(.command) {
                    clipControls.select(.init(ids: [], primary: nil))
                }
                let frame = clock.framePlacement(point.x / scale * Double(sampleRate),
                    within: 0...max(trackEnd, frameLimit), scale: scale, snap: !shiftHeld).frame
                seek(frame)
            })
            .gesture(marqueeGesture(scale: scale, size: CGSize(width: viewport, height: height)))
            .accessibilityHidden(true)
    }

    private func emptyOrigin(_ point: CGPoint, scale: Double) -> CGPoint? {
        EditorClipGestures.emptyPoint(point, offset: horizontalOffset,
                                              pointsPerFrame: scale / Double(sampleRate), clips: track.clips)
    }

    private func marqueeGesture(scale: Double, size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 3, coordinateSpace: .named(Self.viewportCoordinates))
            .updating($pointerDown) { _, active, _ in active = true }
            .onChanged { value in
                guard !gestureCancelled, editable, appearsActive else { return }
                if !clipDrag.selecting {
                    guard !SoundDeskEvent.modifierFlags.contains(.command),
                          clipDrag.beginMarquee(at: value.startLocation, offset: horizontalOffset, size: size,
                                               pointsPerFrame: scale / Double(sampleRate), clips: track.clips,
                                               toggles: shiftHeld, controls: clipControls) else { return }
                }
                updateMarquee(to: value.location)
            }
            .onEnded { value in
                guard clipDrag.selecting, !gestureCancelled, editable, appearsActive else { return }
                updateMarquee(to: value.location)
                endInteraction()
            }
    }

    private func updateMarquee(to point: CGPoint? = nil) {
        clipDrag.updateMarquee(to: point, offset: horizontalOffset, clips: track.clips, controls: clipControls)
    }

    private func moveGesture(_ clip: Clip, scale: Double) -> some Gesture {
        DragGesture(minimumDistance: 3, coordinateSpace: .global)
            .updating($pointerDown) { _, active, _ in active = true }
            .onChanged { value in
                guard !gestureCancelled, editable, appearsActive else { return }
                if clipDrag.movingClip == nil {
                    let geometry = TimelineClipSnapGeometry(clock: clock, scale: scale, sampleRate: sampleRate)
                    let additive = shiftHeld || (SoundDeskEvent.modifierFlags.contains(.command) && !optionHeld)
                    guard clipDrag.beginMove(clip.id, at: horizontalOffset, geometry: geometry,
                                             extending: additive, controls: clipControls) else { return }
                }
                updatePlacement(translation: value.translation.width)
            }
            .onEnded { value in
                guard clipDrag.movingClip != nil, !gestureCancelled, editable, appearsActive else { return }
                clipDrag.finishMove(translation: value.translation.width, offset: horizontalOffset,
                                    free: shiftHeld, copy: optionHeld, controls: clipControls)
            }
    }

    private func fadeArtwork(_ clips: [Clip], scale: Double,
                             visible: Range<CGFloat>, height: CGFloat) -> some View {
        Canvas { context, size in
            for clip in clips {
                let start = x(clip.startFrame, scale) - visible.lowerBound
                let draggingFade = edgeDrag?.kind.isFade == true && edgeDrag?.clip.id == clip.id
                let active = hoveredClip == clip.id || self.clip?.id == clip.id || draggingFade
                for geometry in TimelineFadeGeometry.edges(for: clip, titleHeight: titleHeight, height: height,
                                                           pointsPerFrame: scale / Double(sampleRate)) {
                    let inFirstCycle = geometry.left || clip.firstCycleFrames >= clip.lengthFrames
                    geometry.paint(in: context, offset: start, viewport: 0...size.width,
                                   showCurve: active, showHandles: inFirstCycle && active && (!optionHeld || draggingFade)) { bounds in
                        let inset = min(max(0, waveformTop - bounds.minY), bounds.height)
                        let body = CGRect(x: bounds.minX, y: bounds.minY + inset,
                                          width: bounds.width, height: bounds.height - inset)
                        if body.height > 0 { fadeWaveforms(clip, geometry, body, clips, context) }
                    }
                }
            }
        }
        .frame(width: visible.upperBound - visible.lowerBound, height: height)
        .clipped()
        .offset(x: visible.lowerBound)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func crossfadeHits(scale: Double, height: CGFloat, visible: Range<CGFloat>) -> some View {
        let owners = track.clips.filter { $0.fades?.fadeIn.crossfade == true || $0.fades?.fadeOut.crossfade == true }
        return ForEach(owners) { clip in
            let start = x(clip.startFrame, scale)
            let edges = TimelineFadeGeometry.edges(for: clip, titleHeight: titleHeight, height: height,
                                                   pointsPerFrame: scale / Double(sampleRate))
            ForEach(edges.filter {
                $0.crossfade && $0.duration > 0 && (clipDrag.movingClip == clip.id ||
                    (start + min($0.zero, $0.full) < visible.upperBound && start + max($0.zero, $0.full) > visible.lowerBound))
            }, id: \.left) { edge in
                clipHitArea(clip, start: start + min(edge.zero, edge.full),
                            width: edge.duration, height: height, scale: scale)
                    .onHover { active in
                        if active { hoveredClip = clip.id }
                        else if hoveredClip == clip.id { hoveredClip = nil }
                    }
                    .accessibilityHidden(true)
            }
        }
    }

    private func crossfadeChrome(_ clips: [Clip], layouts: [UUID: TimelineCrossfadeLayout],
                                 selectedIDs: Set<UUID>, scale: Double, visible: Range<CGFloat>, height: CGFloat) -> some View {
        Canvas { context, size in
            for clip in clips {
                guard let layout = layouts[clip.id] else { continue }
                let start = x(clip.startFrame, scale) - visible.lowerBound + layout.leadingHeaderOffset
                let end = x(clip.endFrame, scale) - visible.lowerBound + layout.trailingHeaderOffset
                guard end > start, start < size.width, end > 0 else { continue }
                let bounds = CGRect(x: start, y: 0, width: end - start, height: size.height)
                let moving = isMoving(clip)
                let selected = selectedIDs.contains(clip.id)
                let title = CGRect(x: start, y: 0, width: bounds.width, height: titleHeight)
                var header = context
                header.clip(to: Path(title))
                let tint = clipColor(clip)
                header.fill(Path(title), with: .color(clipHeaderColor(tint)))
                header.draw(Text(clip.name).font(.system(size: 11, weight: .semibold)),
                            at: CGPoint(x: start + 6, y: title.midY), anchor: .leading)
                let line: CGFloat = selected || moving ? 2 : 1
                context.stroke(Path(bounds.insetBy(dx: line / 2, dy: line / 2)),
                               with: .color(selected || moving ? accent : tint.opacity(0.7)),
                               style: .init(lineWidth: line, dash: moving ? [4, 3] : []))
            }
        }
        .frame(width: visible.upperBound - visible.lowerBound, height: height)
        .clipped().offset(x: visible.lowerBound)
        .allowsHitTesting(false).accessibilityHidden(true)
    }

    private func clipMenu(_ clip: Clip) -> some View {
        TimelineClipMenuItems(context: true,
                              label: { $0 == .mute && clip.muted == true ? "Enable" : $0.label },
                              enabled: { editable && canAudioCommand($0, clip) },
                              perform: { audioCommand($0, clip) })
    }

    @ViewBuilder
    private func fadeHandles(_ clip: Clip, scale: Double, height: CGFloat) -> some View {
        let edges = TimelineFadeGeometry.edges(for: clip, titleHeight: titleHeight, height: height,
                                             pointsPerFrame: scale / Double(sampleRate))
        ForEach(edges.filter { $0.left || clip.firstCycleFrames >= clip.lengthFrames }, id: \.left) { geometry in
            fadeHandle(clip, geometry: geometry, kind: .fadeDuration, at: geometry.handle, scale: scale)
            if geometry.duration > 0 {
                fadeHandle(clip, geometry: geometry, kind: .fadeShape, at: geometry.shape, scale: scale)
            }
        }
    }

    private func fadeHandle(_ clip: Clip, geometry: TimelineFadeGeometry, kind: Edge.Kind,
                            at position: CGPoint, scale: Double) -> some View {
        edgeHandle(clip, left: geometry.left, kind: kind, scale: scale, bodyHeight: geometry.bodyHeight,
                   width: 10, height: 10)
            .offset(x: x(clip.startFrame, scale) + position.x - 5, y: position.y - 5)
            .accessibilityLabel(geometry.left ? "Fade In" : "Fade Out")
    }

    private func clipEdges(_ clip: Clip, scale: Double, height: CGFloat) -> some View {
        let start = x(clip.startFrame, scale)
        let end = x(clip.endFrame, scale)
        let width = min(6, (end - start) / 2)
        let bodyHeight = max(0, height - titleHeight)
        return ForEach(clip.firstCycleFrames < clip.lengthFrames ? [true] : [true, false], id: \.self) { left in
            let touches = track.clips.contains { other in
                other.id != clip.id && (left ? other.endFrame == clip.startFrame : other.startFrame == clip.endFrame)
            }
            VStack(spacing: 0) {
                edgeHandle(clip, left: left, kind: .repeat, scale: scale, bodyHeight: bodyHeight,
                           width: width, height: min(titleHeight, height))
                edgeHandle(clip, left: left, kind: touches ? .boundary : .trim, scale: scale, bodyHeight: bodyHeight,
                           width: width, height: bodyHeight)
            }
            .offset(x: left ? start : end - width)
            .accessibilityHidden(true)
        }
    }

    private func edgeHandle(_ clip: Clip, left: Bool, kind: Edge.Kind, scale: Double, bodyHeight: CGFloat,
                            width: CGFloat, height: CGFloat) -> some View {
        Color.clear.frame(width: width, height: height)
            .contentShape(Rectangle())
            .pointerStyle(TimelineClipEdgePointer.style(
                TimelineClipEdgePointer.cursor(for: kind, left: left, option: optionHeld, shift: shiftHeld)))
            .onTapGesture { select(clip) }
            .gesture(DragGesture(minimumDistance: 2, coordinateSpace: .global)
                .updating($pointerDown) { _, active, _ in active = true }
                .onChanged { value in
                    guard !gestureCancelled, editable, appearsActive else { return }
                    if edgeDrag == nil {
                        guard !clipControls.active, !kind.isFade || !optionHeld else { return }
                        let selectedAudio = selectedAudio()
                        let includesClip = selectedAudio.contains { $0.id == clip.id }
                        let extends = !SoundDeskEvent.modifierFlags.intersection([.shift, .command]).isEmpty
                        let targets = includesClip ? selectedAudio.map(\.id) :
                            [clip.id] + (extends ? selectedAudio.map(\.id) : [])
                        let bounds = kind == .repeat
                            ? clipControls.loopBounds([clip.id] + targets.filter { $0 != clip.id }, left) : nil
                        let geometry = TimelineClipSnapGeometry(clock: clock, scale: scale, sampleRate: sampleRate)
                        edgeDrag = .init(clip: clip, clips: targets, kind: kind, left: left, geometry: geometry,
                                         initialOffset: horizontalOffset, edgeBounds: bounds, bodyHeight: bodyHeight)
                        clipControls.active = true
                        if !includesClip { select(clip) }
                    }
                    edgeDrag?.translation = value.translation
                    updatePlacement()
                }
                .onEnded { value in
                    guard var drag = edgeDrag, !gestureCancelled, editable, appearsActive else { return }
                    drag.translation = value.translation
                    let event = SoundDeskInput.event
                    let flags = event?.type == .leftMouseUp ? event?.modifierFlags : nil
                    let modifiers = flags ?? SoundDeskEvent.modifierFlags
                    let edit = drag.edit(offset: horizontalOffset, free: modifiers.contains(.shift),
                                         stretch: modifiers.contains(.option))
                    previewEdge(edit)
                    if edit.request.delta != 0 || edit.request.levelDelta != 0 {
                        clipControls.commit(.init(tracks: [], clips: [], edge: edit.request))
                    }
                    endInteraction()
                })
    }

    private func updatePlacement(translation: CGFloat? = nil) {
        if let edgeDrag {
            previewEdge(edgeDrag.edit(offset: horizontalOffset, free: shiftHeld, stretch: optionHeld))
        } else {
            clipDrag.updateMove(translation: translation, offset: horizontalOffset,
                                free: shiftHeld, copy: optionHeld, controls: clipControls)
        }
    }

    private func previewEdge(_ edit: (request: TimelineClipPlacement.Edge, target: Double?)) {
        let placement = edit.request.delta == 0 && edit.request.levelDelta == 0 ? nil
            : TimelineClipPlacement(tracks: [], clips: [], edge: edit.request)
        clipDrag.updatePreview(placement, controls: clipControls)
        edgeSnap.update(clipDrag.preview != nil || placement == nil ? edit.target : nil)
    }

    private func endInteraction(restoreSelection: Bool = false) {
        clipDrag.end(clipControls, restoreSelection: restoreSelection)
        edgeDrag = nil
        edgeSnap.reset()
    }

    private func cancelInteraction() -> Bool {
        guard edgeDrag != nil || clipDrag.movingClip != nil || clipDrag.selecting else { return false }
        endInteraction(restoreSelection: true)
        gestureCancelled = pointerDown
        return true
    }

}


struct ClipAnalysisSource: Equatable {
    let session: ObjectIdentifier
    let project: UUID?
    let revision: UInt64
    let sampleRate: UInt32
}

struct ClipInspector: View {
    let clips: [SoundDeskProject.Clip]
    let audio: [SoundDeskProject.Clip]
    let clip: SoundDeskProject.Clip?
    let marquee: TimelineMarqueeDrag?
    let editor: Bool
    let tracks: [SoundDeskProject.Track]
    let assets: [SoundDeskProject.Asset]
    let editable: Bool
    let source: ClipAnalysisSource
    let shiftHeld: Bool
    let border: Color
    let background: Color
    let analyze: (SoundDeskPlayback.AudioAnalysis) async -> SoundDeskPlayback.TransientReply?
    let edit: (TimelineClipPlacement.EditorEdit) -> Void
    let reportError: (String) -> Void

    private struct AnalysisInput: Equatable {
        let source: ClipAnalysisSource
        let reference: SoundDeskProject.Clip?
        let neighbors: [SoundDeskProject.Clip]
    }

    private struct OptionRequest: Equatable {
        let input: AnalysisInput
        let tempo: Bool
    }

    @State private var analysis: (AnalysisInput, SoundDeskPlayback.TransientReply)?
#if WORKFLOW_EVIDENCE
    var workflowDisplay: DisplaySnapshot?
#endif

    var body: some View {
        let current = clip.map { TimelineMarqueeDrag.Options(clip: $0, clips: clips, audio: audio) }
        let displayed = clip ?? marquee?.lastOptions?.clip
        let asset = displayed.flatMap { clip in
            editor ? assets.last { $0.id == clip.assetId } : assets.first { $0.id == clip.assetId }
        }
        let reference = clip == nil ? nil : (audio.first { $0.id == clip?.id } ?? audio.first)
        let neighbors = reference.flatMap { reference in
            tracks.first { $0.clips.contains { $0.id == reference.id } }?.clips.filter {
                $0.endFrame == reference.startFrame || $0.startFrame == reference.endFrame
            }
        } ?? []
        let input = AnalysisInput(source: source, reference: reference, neighbors: neighbors)
        let reply = analysis?.0 == input ? analysis?.1 : nil
        let needsTempo = clips.count == 1 && reference != nil
        let request = OptionRequest(input: input, tempo: needsTempo)
        // Hidden rows retain their display values only. Requests and commands
        // above always follow the live selection, including the empty set.
        let retained = clip == nil ? marquee?.lastOptions : nil
        let values = reply ?? (retained != nil && analysis?.0.source == source ? analysis?.1 : nil)
        let targets = marquee == nil ? AudioClipOptions.Targets(source: source, editor: editor,
            ordered: clips.map(\.id), primary: clip?.id, reference: reference?.id) : nil
        return AudioClipOptions(clip: displayed, asset: asset, sourceTempo: values?.sourceTempo,
            sampleRate: source.sampleRate, border: border, background: background,
            editable: editable, fadeLimits: values?.crossfadeLimits ?? [], showsHeader: editor,
            selection: retained?.clips ?? clips, audioSelection: retained?.audio ?? audio,
            beatAssets: editor || displayed == nil ? [] : assets.filter { $0.beatPattern != nil }.map(\.id),
            shiftHeld: shiftHeld, targets: targets, empty: clip == nil, edit: edit, reportError: reportError)
        .onChange(of: marquee == nil ? nil : current, initial: true) { _, options in
            if let options { marquee?.lastOptions = options }
        }
#if WORKFLOW_EVIDENCE
        .onChange(of: DisplaySnapshot.ClipOptions(editor: editor, focus: clip?.id,
            targets: clips.map(\.id), editable: editable), initial: true) { _, value in
            workflowDisplay?.workflowClipOptions = value
        }
        .onDisappear { workflowDisplay?.workflowClipOptions = nil }
#endif
        .task(id: request) {
            // Keep one matching result across empty space and changes to secondary targets.
            guard !Task.isCancelled, let reference,
                  reply == nil || reply?.error != nil || (needsTempo && reply?.sourceTempo == nil) else { return }
            let result = await analyze(.init(clips: [], focusClip: reference.id,
                                             tempoAsset: needsTempo ? reference.assetId : nil))
            guard !Task.isCancelled else { return }
            analysis = (input, result ?? .init(markers: [:], error: "Audio analysis could not start.", sourceTempo: "Unavailable"))
        }
    }
}

private struct AudioClipOptions: View {
    typealias Clip = SoundDeskProject.Clip
    typealias Edit = TimelineClipPlacement.EditorEdit

    struct Targets: Equatable {
        let source: ClipAnalysisSource
        let editor: Bool
        let ordered: [UUID]
        let primary: UUID?
        let reference: UUID?
    }

    let clip: Clip?
    let asset: SoundDeskProject.Asset?
    let sourceTempo: String?
    let sampleRate: UInt32
    let border: Color
    let background: Color
    let editable: Bool
    let fadeLimits: [UInt64]
    let showsHeader: Bool
    let selection: [Clip]
    let audioSelection: [Clip]
    let beatAssets: [UUID]
    let shiftHeld: Bool
    let targets: Targets?
    let empty: Bool
    let edit: (Edit) -> Void
    let reportError: (String) -> Void

    @State private var scroll = ScrollPosition(edge: .top)
    @State private var draftCancellation = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if showsHeader {
                EditorSidebarHeader(title: "Clip Options") { EmptyView() }
                Rectangle().fill(border).frame(height: 1).allowsHitTesting(false)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if let clip {
                        fields(for: clip)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background { OverlayScrollers().accessibilityHidden(true) }
            }
            .scrollPosition($scroll)
            .opacity(empty ? 0 : 1)
            .accessibilityHidden(empty)
            .allowsHitTesting(!empty)
            .overlay(alignment: .topLeading) {
                if empty {
                    Text("Select a clip").foregroundStyle(.secondary).frame(height: 30)
                        .padding(.horizontal, 10).padding(.vertical, 8)
                }
            }
            // The marquee disables editing and cancels drafts. Keep the form mounted
            // through release and reset the scroll position for the next edit.
            .onChange(of: targets) { previous, current in
                guard current != nil else { return }
                if previous != nil { draftCancellation &+= 1 }
                scroll.scrollTo(edge: .top)
            }
        }
        .font(.caption)
        .controlSize(.small)
        .background(background)
    }

    private struct GeneralValues: Equatable {
        let clip: Clip
        let clips: [Clip]
        let audio: [Clip]
        let name: String?
        let path: String?
        let kind: String?
        let beatAssets: [UUID]
        let tempo: String?
        let border: Color
        let background: Color
    }

    private struct FadeValues: Equatable {
        let clip: Clip
        let limits: [UInt64]
        let rate: UInt32
        let border: Color
        let background: Color
    }

    private func fields(for clip: Clip) -> some View {
        let clips = selection.isEmpty ? [clip] : selection
        let audio = audioSelection
        let reference = audio.first(where: { $0.id == clip.id }) ?? audio.first
        let preview = targets == nil && !editable
        let general = GeneralValues(clip: clip, clips: clips, audio: audio, name: asset?.name,
                                    path: asset?.source?.path, kind: asset?.catalogType,
                                    beatAssets: beatAssets, tempo: sourceTempo, border: border, background: background)
        return VStack(alignment: .leading, spacing: 8) {
            StablePreview(value: preview ? general : nil) {
                EditorOptionsGroup(title: "General", background: background, border: border) {
                    generalFields(clip, clips: clips, audio: audio)
                    if let reference, audio.count > 1 {
                        Text("Values shown for \(reference.name). Changes apply to the selected audio clips.")
                            .foregroundStyle(.secondary)
                            .padding(.vertical, 5)
                    }
                }
            }.equatable()
            if let reference {
                let fades = FadeValues(clip: reference, limits: fadeLimits, rate: sampleRate,
                                       border: border, background: background)
                StablePreview(value: preview ? fades : nil) {
                    fadeOptions(reference, targets: audio, left: true)
                    fadeOptions(reference, targets: audio, left: false)
                }.equatable()
            }
        }
    }

    @ViewBuilder
    private func generalFields(_ clip: Clip, clips: [Clip], audio: [Clip]) -> some View {
        let multiple = clips.count > 1
        Group {
            row("Name") {
                if multiple {
                    Text("Multiple clips selected").foregroundStyle(.secondary)
                } else {
                    TransportReadout(label: "Clip name", value: clip.name, dragEnabled: false, cancellation: draftCancellation,
                        editor: .init(text: { $0 }, parse: { name in
                            guard !name.isEmpty,
                                  !name.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains) else { return nil }
                            return name
                        }, invalidMessage: "Enter a valid clip name."),
                        text: { $0 }, adjusted: { name, _ in name },
                        update: { edit(.init(operation: .audioName, clip: clip.id, name: $0)) }, reportError: reportError)
                    .help(clip.name)
                    .disabled(!editable)
                }
            }
            let path = asset?.source?.path ?? ""
            let source = if multiple { "Multiple clips selected" }
                else if asset?.catalogType == "MIDI" { "MIDI pattern" }
                else if asset?.catalogType == "Beats" { "Beat pattern" }
                else { path.isEmpty ? asset?.name ?? clip.name : URL(fileURLWithPath: path).lastPathComponent }
            row("Source") { Text(source).lineLimit(1).foregroundStyle(.secondary).help(path.isEmpty ? source : path) }
            if !multiple, !audio.isEmpty {
                row("Source tempo") { Text(sourceTempo ?? "Analyzing…").foregroundStyle(.secondary) }
            }
            clipNumber(.gain, primary: clip, clips: clips)
            if asset?.catalogType != "Beats" {
                let beatIDs = Set(beatAssets)
                clipNumber(.transpose, primary: clip, clips: clips.filter { !beatIDs.contains($0.assetId) })
            }
            if !audio.isEmpty {
                channelRows(audio)
            }
        }
    }

    private func channelRows(_ clips: [Clip]) -> some View {
        return Group {
            row("Channels") {
                let pair = MixTogglePair(
                    label: "Channel selection",
                    leading: .init(symbol: "L", label: "Left channel", isOn: channel(clips, \.left),
                                   fill: Color.primary.opacity(0.18), isSegment: true),
                    trailing: .init(symbol: "R", label: "Right channel", isOn: channel(clips, \.right),
                                    fill: Color.primary.opacity(0.18), isSegment: true)
                )
                let invert = AudioOptionCheckbox(label: "Invert channels", isOn: channel(clips, \.isSwapped))
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) {
                        pair
                        Spacer(minLength: 0)
                        invert
                    }
                    VStack(alignment: .leading, spacing: 4) {
                        pair
                        invert
                    }
                    .padding(.vertical, 4)
                }
            }
            row("Polarity") {
                AudioOptionCheckbox(label: "Invert polarity", isOn: channel(clips, \.inverted))
                    .frame(maxWidth: .infinity, alignment: .trailing)
            }
        }
        .disabled(!editable)
    }

    private func channel(_ clips: [Clip], _ key: WritableKeyPath<Clip.Channels, Bool>) -> Binding<Bool> {
        Binding(get: { clips.allSatisfy { ($0.channels ?? .standard)[keyPath: key] } }, set: { value in
            submit(clips.compactMap { clip in
                var channels = clip.channels ?? .standard
                guard channels[keyPath: key] != value else { return nil }
                channels[keyPath: key] = value
                return .init(operation: .audioChannels, clip: clip.id, channels: channels)
            })
        })
    }

    private enum ClipNumber: String {
        case gain = "Gain"
        case transpose = "Transpose"

        var range: ClosedRange<Double> { self == .gain ? -1000...60 : -48...48 }
        var step: Double { self == .gain ? 0.1 : 1 }
        var unit: String { self == .gain ? "dB" : "semitones" }

        func value(_ clip: Clip) -> Double { self == .gain ? clip.gainDb ?? 0 : Double(clip.transpose ?? 0) }

        func text(_ value: Double) -> String {
            if self == .transpose { return "\(Int(value)) semitones" }
            return value <= -1000 ? "−∞ dB" : String(format: "%.1f dB", value)
        }

        func parse(_ draft: String) -> Double? {
            let number = draft.hasSuffix(unit)
                ? String(draft.dropLast(unit.count)).trimmingCharacters(in: .whitespaces)
                : draft
            if self == .transpose { return Int(number).flatMap { (-48...48).contains($0) ? Double($0) : nil } }
            if ["−∞", "-∞", "-inf"].contains(number) { return -1000 }
            return AudioClipOptions.decimal(number).flatMap { value in
                value.isFinite ? min(range.upperBound, max(range.lowerBound, value)) : nil
            }
        }
    }

    private enum ClipNumberChange: Equatable {
        case saved, offset(Double), absolute(Double)
    }

    private func clipNumber(_ number: ClipNumber, primary: Clip, clips: [Clip]) -> some View {
        let values = clips.map(number.value)
        let primaryValue = number.value(primary)
        let movable = number == .gain ? values.filter { $0 > -1000 } : values
        let fromSilence = movable.isEmpty
        let range = fromSilence ? 0...120 :
            (number.range.lowerBound - (movable.min() ?? 0))...(number.range.upperBound - (movable.max() ?? 0))
        let multiple = values.count > 1
        let readout: (ClipNumberChange) -> String = { change in
            switch change {
            case .saved:
                values.allSatisfy { $0 == primaryValue } ? number.text(primaryValue) : "Multiple values"
            case .offset(let delta):
                multiple ? String(format: number == .gain ? "%+.2f dB" : "%+.0f semitones", delta)
                    : number.text(fromSilence ? -60 + delta : primaryValue + delta)
            case .absolute(let value):
                number.text(value)
            }
        }
        return row(number.rawValue) {
            TransportReadout(label: number.rawValue, value: ClipNumberChange.saved, shiftHeld: shiftHeld,
                commitsOnRelease: true, dragLimits: { _ in (range.lowerBound / number.step)...(range.upperBound / number.step) },
                cancellation: draftCancellation, editor: .init(text: { _ in number.text(primaryValue) },
                              parse: { number.parse($0).map(ClipNumberChange.absolute) },
                              invalidMessage: "Enter a valid \(number.rawValue.lowercased())."),
                text: readout, adjusted: { _, units in
                    let resolution = number == .gain && shiftHeld ? 10.0 : 1
                    let delta = (units * resolution).rounded(.towardZero) * number.step / resolution
                    return delta == 0 ? .saved : .offset(delta)
                }, update: { change in
                    submit(clips.compactMap { clip in
                        let original = number.value(clip)
                        let value: Double
                        switch change {
                        case .saved: return nil
                        case .absolute(let next): value = next
                        case .offset(let delta):
                            if fromSilence { value = -60 + delta }
                            else if number == .gain, original <= -1000 { return nil }
                            else { value = original + delta }
                        }
                        let bounded = min(number.range.upperBound, max(number.range.lowerBound, value))
                        guard bounded != original else { return nil }
                        return number == .gain
                            ? .init(operation: .audioGain, clip: clip.id, gainDb: bounded)
                            : .init(operation: .audioTranspose, clip: clip.id, transpose: Int(bounded))
                    })
                }, reportError: reportError)
            .disabled(!editable)
        }
    }

    private func submit(_ edits: [Edit]) {
        guard let first = edits.first else { return }
        edit(edits.count == 1 ? first : .init(operation: .batch, clip: first.clip, edits: edits))
    }

    private func fadeOptions(_ clip: Clip, targets: [Clip], left: Bool) -> some View {
        let title = left ? "Fade in" : "Fade out"
        let fade = (left ? clip.fades?.fadeIn : clip.fades?.fadeOut) ?? .standard
        let crossfade = fade.crossfade == true
        let index = left ? 0 : 1
        // Keep the validated duration visible while refreshed limits are pending.
        let crossfadeLimit = fadeLimits.indices.contains(index) ? fadeLimits[index] : (crossfade ? fade.lengthFrames : 0)
        let limit = crossfade ? crossfadeLimit : clip.lengthFrames - 1
        let rate = Double(sampleRate)
        let effectiveFrames = min(fade.lengthFrames, limit)
        let duration = Double(effectiveFrames) * 1000 / rate
        let level = (Double(fade.midpoint) - 0.5) * 200
        let midpoint = Double(fade.midpointPosition ?? SoundDeskDefaults.shared.fadeMidpointPosition)
        let position = (crossfade ? 1 - midpoint : midpoint) * 100
        let apply: (Edit.FadeChange) -> Void = { change in
            edit(.init(operation: .audioFades, clip: clip.id, left: left, clips: targets.map(\.id), fadeChange: change))
        }
        return EditorOptionsGroup(title: title, background: background, border: border) {
            row("Mode", labelWidth: nil) {
                EditorOptionMenu(title: title + " mode", selection: crossfade,
                                 choices: [.init(id: false, name: "Fade"), .init(id: true, name: "Crossfade")],
                                 allowsChoice: { !$0 || crossfade || crossfadeLimit > 0 }) { choice in
                    apply(.init(crossfade: choice))
                }
                .disabled(!editable)
            }
            number("Duration", duration, accessibility: title + " duration",
                   range: 0...(Double(limit) * 1000 / rate), step: 1, unit: "ms", enabled: limit > 0,
                   text: { String(format: "%.0f ms", $0) }) { value in
                let frames = (value * rate / 1000).rounded()
                let next = frames >= Double(limit) ? limit : UInt64(frames)
                let delta = next >= fade.lengthFrames ? Int64(clamping: next - fade.lengthFrames)
                    : -Int64(clamping: fade.lengthFrames - next)
                if delta != 0 { apply(.init(durationDelta: delta)) }
            }
            number("Shape", level, accessibility: title + " shape", range: -70...70, step: 1, unit: "%", enabled: duration > 0,
                   text: { String(format: "%.0f%%", $0) }) { value in
                apply(.init(levelDelta: (value - level) / 200))
            }
            number("Position", position, accessibility: title + " position", range: 15...85, step: 0.5, unit: "%",
                   enabled: duration > 0, text: { String(format: "%g%%", ($0 * 10).rounded() / 10) }) { value in
                apply(.init(positionDelta: (value - position) / 100))
            }
        }
    }

    private func number(
        _ label: String, _ value: Double, accessibility: String? = nil, range: ClosedRange<Double>,
        step: Double, unit: String, enabled: Bool = true, text: @escaping (Double) -> String,
        update: @escaping (Double) -> Void
    ) -> some View {
        let name = accessibility ?? label
        let bounded: (Double) -> Double = { min(range.upperBound, max(range.lowerBound, $0)) }
        return row(label) {
            TransportReadout(label: name, value: value, shiftHeld: shiftHeld, commitsOnRelease: true,
                dragLimits: { origin in ((range.lowerBound - origin) / step)...((range.upperBound - origin) / step) },
                cancellation: draftCancellation, editor: .init(text: text, parse: { draft in
                    let number = draft.hasSuffix(unit)
                        ? String(draft.dropLast(unit.count)).trimmingCharacters(in: .whitespaces)
                        : draft
                    return Self.decimal(number).flatMap { $0.isFinite ? bounded($0) : nil }
                }, invalidMessage: "Enter a valid value for \(name.lowercased())."),
                text: text, adjusted: { origin, offset in bounded(origin + offset * step) },
                update: { if $0 != value { update($0) } }, reportError: reportError)
            .disabled(!editable || !enabled)
        }
    }

    private func row<Content: View>(_ label: String, labelWidth: CGFloat? = 68,
                                    @ViewBuilder _ content: () -> Content) -> some View {
        EditorOptionRow(title: label, border: border, labelWidth: labelWidth) {
            content()
        }
    }

    nonisolated private static func decimal(_ text: String) -> Double? {
        Double(text.replacingOccurrences(of: ",", with: "."))
    }
}

#if os(macOS)
private struct AudioOptionCheckbox: NSViewRepresentable {
    let label: String
    @Binding var isOn: Bool

    func makeCoordinator() -> BooleanOptionTarget { BooleanOptionTarget(value: $isOn) }

    func makeNSView(context: Context) -> NSButton {
        let button = NSButton(checkboxWithTitle: "Invert", target: context.coordinator,
                              action: #selector(BooleanOptionTarget.toggle(_:)))
        button.controlSize = .small
        button.font = .systemFont(ofSize: NSFont.systemFontSize(for: .small))
        button.setAccessibilityLabel(label)
        return button
    }

    func updateNSView(_ button: NSButton, context: Context) {
        context.coordinator.value = $isOn
        let state: NSControl.StateValue = isOn ? .on : .off
        if button.state != state { button.state = state }
        let enabled = context.environment.isEnabled
        if button.isEnabled != enabled { button.isEnabled = enabled }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSButton, context: Context) -> CGSize? {
        nsView.intrinsicContentSize
    }
}

struct BinaryPicker: NSViewRepresentable {
    let label: String
    let titles: (String, String)
    var secondEnabled = true
    @Binding var selection: Bool

    func makeCoordinator() -> BooleanOptionTarget { BooleanOptionTarget(value: $selection) }

    func makeNSView(context: Context) -> NSPopUpButton {
        let popup = NSPopUpButton(frame: .zero, pullsDown: false)
        popup.controlSize = .small
        popup.font = .systemFont(ofSize: NSFont.systemFontSize(for: .small))
        popup.contentTintColor = .labelColor
        popup.addItems(withTitles: [titles.0, titles.1])
        popup.menu?.autoenablesItems = false
        popup.target = context.coordinator
        popup.action = #selector(BooleanOptionTarget.select(_:))
        popup.setAccessibilityLabel(label)
        return popup
    }

    func updateNSView(_ popup: NSPopUpButton, context: Context) {
        context.coordinator.value = $selection
        if let item = popup.item(at: 1), item.isEnabled != secondEnabled { item.isEnabled = secondEnabled }
        let selected = selection ? 1 : 0
        if popup.indexOfSelectedItem != selected { popup.selectItem(at: selected) }
        let enabled = context.environment.isEnabled
        if popup.isEnabled != enabled { popup.isEnabled = enabled }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSPopUpButton, context: Context) -> CGSize? {
        let intrinsic = nsView.intrinsicContentSize
        return CGSize(width: proposal.width ?? intrinsic.width, height: intrinsic.height)
    }
}

@MainActor
final class BooleanOptionTarget: NSObject {
    var value: Binding<Bool>

    init(value: Binding<Bool>) { self.value = value }

    @objc func toggle(_ sender: NSButton) { value.wrappedValue = sender.state == .on }
    @objc func select(_ sender: NSPopUpButton) { value.wrappedValue = sender.indexOfSelectedItem == 1 }
}
#else
private struct AudioOptionCheckbox: View {
    let label: String
    @Binding var isOn: Bool
    var body: some View {
        Toggle(isOn: $isOn) {
            Label("Invert", systemImage: isOn ? "checkmark.square.fill" : "square")
                .font(.system(size: 10))
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
        }
        .toggleStyle(.button)
        .buttonStyle(SoundDeskControlStyle(cornerRadius: 4, drawsSurface: false))
        .accessibilityLabel(label)
    }
}
struct BinaryPicker: View {
    let label: String
    let titles: (String, String)
    var secondEnabled = true
    @Binding var selection: Bool
    var body: some View {
        Picker(label, selection: $selection) {
            Text(titles.0).tag(false)
            Text(titles.1).tag(true).disabled(!secondEnabled)
        }.labelsHidden().tint(.primary)
    }
}
#endif
