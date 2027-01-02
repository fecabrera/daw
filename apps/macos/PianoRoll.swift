import SwiftUI

/// Converts source ticks to arrangement frames through trim, stretch, and tempo.
struct PianoRoll: View {
    typealias Clip = SoundDeskProject.Clip
    typealias Pattern = SoundDeskProject.Asset.MIDI
    typealias Note = Pattern.Note
    typealias Changes = TimelineClipPlacement.MIDIChanges
    private typealias NoteID = MIDINoteID

    @Observable final class Viewport {
        var zoom = 0.0
        var zoomSpan: Double?
        var noteHeight = 0.5
        var offset = CGPoint.zero
        var unit: Double?
        var pendingView: ProjectEditorViewport?
    }

    let track: SoundDeskProject.Track
    let activeClip: Clip?
    let patterns: [UUID: Pattern]
    let clock: ProjectClock
    let sampleRate: UInt32
    let playhead: () -> UInt64
    let playing: Bool
    let accent: Color
    let border: Color
    let headerBackground: Color
    let palette: SoundDeskTheme.Palette?
    @Binding var loopRange: ClosedRange<UInt64>
    @Binding var shiftHeld: Bool
    @Binding var loopEnabled: Bool
    let loopTint: Color
    let frameLimit: UInt64
    let seek: (UInt64) -> Void
    @Binding var playheadDrag: EditorRuler.PlayheadDrag
    let editable: Bool
    let optionHeld: Bool
    let commandHeld: Bool
    @Bindable var savedViewport: Viewport
    let edit: ([Changes]) -> Void
    let createGap: (TimelineClipPlacement.MIDIGap) -> Bool
    let previewDraw: (UUID, Note) -> [Note]?
    let pendingNote: UUID?
    let transportPlaying: Bool
    let previewNotePitch: (MIDIPitchPreview?) -> Void
    let moveNotes: ([Changes], UUID?) -> Bool
    let clipControls: EditorClipControls
    let keyboardFocus: FocusState<SoundDeskKeyboardFocus?>.Binding
    @Binding var noteClipboardFocused: Bool
    let clipCommand: (TimelineClipCommand, Clip) -> Void
    let canClipCommand: (TimelineClipCommand, Clip) -> Bool
    let selectClip: (Clip) -> Void
    let clipColor: (Clip) -> Color
    let scales: [CatalogLibrary.Scale]
    let projectID: UUID?
    let options: SoundDeskProject.Track.MIDIInput?
    let editScale: (SoundDeskProject.Track.MIDIInput) -> Void
    @Binding var auditionEnabled: Bool
    let audition: (SoundDeskPlayback.EditorAudition?) -> Void
    let releaseAudition: () -> Void
    let reportError: (String) -> Void

    @State private var selection: Set<NoteID> = []
    @State private var drawVelocity = SoundDeskDefaults.shared.midiDrawVelocity
    @State private var velocityAdjustment: VelocityAdjustment?
    @State private var velocityStroke: VelocityStroke?
    @GestureState private var drawingVelocity = false
    @State private var beganVelocityGesture = false
    @Environment(\.self) private var environment
    @State private var trackingVelocity = false
    @State private var draw = false
    private var zoom: Double {
        get { savedViewport.zoom }
        nonmutating set { savedViewport.zoom = newValue }
    }
    private var zoomSpan: Double? { savedViewport.zoomSpan }
    private var noteHeight: Double {
        get { savedViewport.noteHeight }
        nonmutating set { savedViewport.noteHeight = newValue }
    }
    @State private var auditionPitch: UInt8?
    @State private var auditioningPressedNote = false
    @AccessibilityFocusState(for: .voiceOver) private var focusedPianoKey: Int?
    @Environment(\.editorFitRequest) private var fitRequest
    @Environment(\.appearsActive) private var appearsActive

    private var offset: CGPoint { savedViewport.offset }
    @State private var viewportAttached = false
    @State private var horizontalRailHovered = false
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowScenario) private var workflowScenario
    @Environment(\.soundDeskWorkflowDisplay) private var workflowDisplay
#endif
    private var showsHorizontalRailForHover: Bool {
#if WORKFLOW_EVIDENCE
        if workflowScenario?.midiHorizontalRailHovered == true { return true }
#endif
        return horizontalRailHovered
    }
    @State private var scroll = ScrollPosition()
    @State private var fittedPosition: CGPoint?
    @State private var gridDrag: GridDrag?
    @State private var releasedDraw: GridDrag.Drawing?
    @State private var releasedGap: MIDIGapDraw.Preview?
    @State private var gridGestureCancelled = false
    @State private var noteDrag: NoteDrag?
    @State private var releasedNoteDrag: NoteDrag?
    @State private var noteGestureCancelled = false
    @State private var clipDrag = EditorClipGestures()
    @State private var edgeDrag: EditorClipEdgeDrag?
    @State private var edgeSnap = TimelineSnapFeedback<Double>()
    @State private var noteTimeSnap = TimelineSnapFeedback<Double>()
    @State private var notePitchSnap = TimelineSnapFeedback<Int>()
    @State private var clipGestureCancelled = false
    @State private var clipShortcuts = false
    @GestureState private var draggingClip = false
    @GestureState private var draggingGrid = false
    @GestureState private var draggingNote = false
    @Environment(\.colorScheme) private var colorScheme
    private let keyWidth = 52.0
    private let rulerHeight = TimelineRulerMetrics.height
    private let headerHeight = 19.0
    private static let headerCoordinates = "MIDI clip headers"
    private var top: Double { rulerHeight + headerHeight }
    private var pitchHeight: Double { 18 * noteHeight }
    private var pianoKeys: PianoKeyboard { .init(width: keyWidth, rowHeight: pitchHeight) }
    private var canAuditionPianoKeys: Bool { auditionEnabled && !transportPlaying && noteEditsAvailable }
    private var modifiers: SoundDeskEvent.ModifierFlags {
        SoundDeskEvent.modifierFlags.union(SoundDeskInput.event?.modifierFlags ?? [])
    }

    private var releaseModifiers: SoundDeskEvent.ModifierFlags {
        if let event = SoundDeskInput.event, event.type == .leftMouseUp { return event.modifierFlags }
        return SoundDeskEvent.modifierFlags
    }

    private struct VelocityCell: Identifiable {
        let clip: UUID
        let asset: UUID
        let note: Note
        var rect: CGRect
        var id: NoteID { .init(clip: clip, note: note.id) }
    }

    private struct VelocityStroke {
        var previous: CGPoint
        var changes: [NoteID: UInt8] = [:]
        let cells: [VelocityCell]
    }

    private struct VelocityAdjustment {
        let edit: TimelineClipPlacement.MIDIVelocityEdit?
        var value: Int
    }

    private struct Entry: Identifiable {
        let clip: Clip
        let pattern: Pattern
        let time: ClipPatternTime
        var id: UUID { clip.id }
        var length: Int { max(1, Int(pattern.lengthTicks ?? 3840)) }
        var bounds: Range<Int> {
            let span = time.firstSpan
            let start = max(0, min(length, Int(ceil(time.tick(span.lowerBound) - 0.001))))
            let end = max(start, min(length, Int(floor(time.tick(span.upperBound) + 0.001))))
            return start..<end
        }
    }

    private struct GridDrag {
        struct Drawing {
            let entry: Entry
            let draft: MIDINoteDraw
            let unit: Double
            let anchorSnap: Double?
            var note: Note
            var preview: [Note]?
        }

        struct Gap {
            let draft: MIDIGapDraw
            let unit: Double
            var preview: MIDIGapDraw.Preview
        }

        var drawing: Drawing?
        var gap: Gap?
        let toggle: Bool
        let previous: Set<NoteID>
        let start: CGPoint
        var end: CGPoint
        var moved = false
        var touchSelection = false

        mutating func move(to point: CGPoint) {
            end = point
            moved = moved || hypot(end.x - start.x, end.y - start.y) >= 4
        }

        var rect: CGRect {
            CGRect(x: min(start.x, end.x), y: min(start.y, end.y),
                   width: max(1, abs(end.x - start.x)), height: max(1, abs(end.y - start.y)))
        }
    }

    private struct NoteDrag {
        let gesture = UUID()
        let anchor: NoteID
        let previous: Set<NoteID>
        let mode: MIDINoteDragMode
        let ids: Set<NoteID>
        let copies: [NoteID: UUID]
        var movement: CGSize = .zero
        var unit: Double
        var copying = false
        var livePitch: MIDIPitchPreview?
        var preview: [Changes] = []

        var copySelection: Set<NoteID>? {
            copying ? Changes.copySelection(in: preview) : nil
        }
    }

    private var entries: [Entry] { entries(for: track.clips) }

    private func entries(for clips: [Clip], previewPatterns: [UUID: Pattern] = [:]) -> [Entry] {
        clips.compactMap { clip in
            (previewPatterns[clip.assetId] ?? patterns[clip.assetId]).map {
                Entry(clip: clip, pattern: $0, time: .init(clip: clip, clock: clock))
            }
        }
    }

    private var trackLength: Double { Double(max(1, frameLimit, track.clips.map(\.endFrame).max() ?? 0)) }
    private var zoomRange: ClosedRange<Double> {
        min(0, zoom, log2((zoomSpan ?? trackLength) / trackLength))...max(10, zoom)
    }

    private var editorContent: some View {
        GeometryReader { geometry in
            let panelWidth = timelineEditorOptionsWidth(in: geometry.size.width)
            let width = max(1, geometry.size.width - panelWidth - 1 - keyWidth)
            let base = width / (zoomSpan ?? trackLength)
            let unit = savedViewport.pendingView.map { $0.zoom / Double(sampleRate) } ?? base * exp2(zoom)
            VStack(spacing: 0) {
                toolbar(compact: geometry.size.width < 830)
                Rectangle().fill(border).frame(height: 1)
                HStack(spacing: 0) {
                    midiOptions.frame(width: panelWidth)
                    Rectangle().fill(border).frame(width: 1)
                    pianoViewport(width: width, base: base, unit: unit)
                }
            }
        }
    }

    private func pianoViewport(width: Double, base: Double, unit: Double) -> some View {
        GeometryReader { area in
            let available = area.size.height - top
            let laneHeight = available >= 24 + 2 * pitchHeight
                ? min(54, max(24, available - 9 * pitchHeight)) : 0
            VStack(spacing: 0) {
                noteViewport(width: width, base: base, unit: unit)
                if laneHeight > 0 {
                    velocityLane(unit: unit, height: laneHeight, width: area.size.width)
                }
            }
            .overlay(alignment: .bottomTrailing) {
                PinnedHorizontalRail(offset: offset.x, viewport: width, contentWidth: pianoContentWidth(unit: unit, viewport: width),
                                     externalHover: showsHorizontalRailForHover, editorLabel: "MIDI Editor") {
                    guard !clipControls.active, gridDrag == nil, noteDrag == nil, velocityStroke == nil else { return }
                    scroll.scrollTo(x: $0, y: offset.y)
                }
                .frame(width: width)
            }
            .onContinuousHover { phase in
                switch phase {
                case .active(let point):
                    if velocityStroke == nil && noteDrag == nil && gridDrag == nil {
                        horizontalRailHovered = point.x >= keyWidth
                            && point.y >= area.size.height - PinnedHorizontalRail.height
                    }
                case .ended:
                    horizontalRailHovered = false
                }
            }
        }
    }

    private func noteViewport(width: Double, base: Double, unit: Double) -> some View {
        GeometryReader { viewport in
            ScrollView([.horizontal, .vertical]) {
                roll(unit: unit, viewport: viewport.size)
                    .background { OverlayScrollers().accessibilityHidden(true) }
            }
            .scrollIndicators(.hidden, axes: .horizontal)
            .modifier(EditorNavigation(position: $scroll, zoom: $savedViewport.zoom,
                range: zoomRange, pinnedWidth: keyWidth,
                pianoRollHeader: top,
                touchNavigationEnabled: {
                    appearsActive && !clipControls.active && gridDrag == nil && noteDrag == nil && velocityStroke == nil
                },
                touchSelection: { selectNotesFromTouch(at: $0, phase: $1, unit: unit) },
                selectedNoteCount: { selection.count },
                verticalZoom: { noteHeight = min(2, max(0.5, noteHeight * $0)) },
                livePlayhead: {
                    let frame = playhead()
                    return .init(frame: frame, x: x(Double(frame), unit),
                                 playing: playing && !clipControls.active && playheadDrag.preview == nil,
                                 looping: loopEnabled)
                },
                primaryClick: { pressNote(at: $0, unit: unit) },
                primaryRelease: {
                    if auditioningPressedNote && noteDrag == nil { endAudition() }
                },
                secondaryClick: { selectNoteForContextMenu(at: $0, unit: unit) }))
            .modifier(TimelineClipHoverPointer { point in noteHoverPointer(at: point, unit: unit) })
#if WORKFLOW_EVIDENCE
            .onChange(of: workflowNotePoints(in: viewport.frame(in: .global), unit: unit), initial: true) { _, points in
                workflowDisplay?.workflowMIDINotePoints = points
            }
#endif
            .onScrollGeometryChange(for: ScrollGeometry.self) { $0 } action: { _, geometry in
                guard viewportAttached else { return }
                let value = geometry.visibleRect.origin
                let limit = max(0, geometry.contentSize.width - geometry.containerSize.width)
                let previousX = offset.x
                savedViewport.offset = .init(x: min(limit, max(0, value.x)), y: max(0, value.y))
                savedViewport.unit = unit
                if previousX != offset.x {
                    updateClipPlacement()
                    updateClipMarquee()
                }
            }
            .onEditorViewportActivation(for: activeClip?.id, request: fitRequest, attached: $viewportAttached) { refit in
                if refit && (zoomSpan != nil || savedViewport.pendingView != nil) {
                    savedViewport.pendingView = nil
                    if zoomSpan == nil { savedViewport.zoomSpan = trackLength }
                    fit(width: width, base: base)
                } else if savedViewport.pendingView != nil {
                    savedViewport.zoomSpan = trackLength
                    savedViewport.zoom = log2(unit / base)
                    savedViewport.unit = unit
                    savedViewport.pendingView = nil
                    scroll.scrollTo(x: offset.x, y: offset.y)
                } else if zoomSpan == nil {
                    savedViewport.zoomSpan = trackLength
                    fit(width: width, base: base, y: centeredPitchOffset(height: viewport.size.height))
                } else {
                    let x = savedViewport.unit.map { offset.x / $0 * unit } ?? offset.x
                    scroll.scrollTo(x: x, y: offset.y)
                }
            }
            .onChange(of: unit) { _, unit in
                if viewportAttached { savedViewport.unit = unit }
            }
            .onChange(of: zoom) { _, _ in
                if let target = fittedPosition {
                    fittedPosition = nil
                    scroll.scrollTo(x: target.x, y: target.y)
                }
            }
            .onChange(of: noteHeight) { previous, current in
                let halfHeight = max(0, viewport.size.height - top) / 2
                let middle = (offset.y + halfHeight) / (18 * previous)
                scroll.scrollTo(x: offset.x, y: max(0, middle * 18 * current - halfHeight))
            }
            .onChange(of: focusedPianoKey) { _, pitch in
                if let pitch, let y = pianoKeys.offset(revealing: pitch, from: offset.y, viewport: viewport.size.height - top) {
                    scroll.scrollTo(x: offset.x, y: y)
                }
            }
#if WORKFLOW_EVIDENCE
            .onChange(of: workflowScenario?.movePianoViewport) { _, move in
                guard move == true else { return }
                zoom += 1
                scroll.scrollTo(x: offset.x + 90, y: offset.y + 36)
            }
#endif
        }
    }

    private func velocityCells(unit: Double, height: Double, width: Double) -> [VelocityCell] {
        let visible = frame(offset.x, unit)..<frame(offset.x + max(0, width - keyWidth), unit)
        let clips = clipDrag.preview.map { entries(for: $0.clips, previewPatterns: $0.midiPatterns) } ?? entries
        let notes: [VelocityCell] = clips.filter { intersects($0, visible) }.flatMap { entry in
            displayNotes(entry).compactMap { note in
                guard let rect = noteRect(note, in: entry, unit: unit) else { return nil }
                return VelocityCell(clip: entry.id, asset: entry.clip.assetId, note: note,
                    rect: CGRect(x: keyWidth + rect.minX - offset.x, y: 2,
                                 width: rect.width, height: height - 4))
            }
        }.sorted {
            ($0.rect.minX, $0.note.pitch, $0.clip.uuidString, $0.note.id.uuidString) <
                ($1.rect.minX, $1.note.pitch, $1.clip.uuidString, $1.note.id.uuidString)
        }
        var cells: [VelocityCell] = []
        var first = 0
        while first < notes.count {
            let left = notes[first].rect.minX
            var end = first + 1
            while end < notes.count && notes[end].rect.minX == left { end += 1 }
            let group = notes[first..<end]
            let wanted = max(left + 34 * Double(group.count), group.map(\.rect.maxX).max() ?? left)
            let right = end < notes.count ? min(wanted, notes[end].rect.minX) : wanted
            let cellWidth = (right - left) / Double(group.count)
            let inset = min(1, cellWidth / 4)
            for (index, var cell) in group.enumerated() {
                cell.rect.origin.x = left + Double(index) * cellWidth + inset
                cell.rect.size.width = cellWidth - 2 * inset
                if cell.rect.maxX > keyWidth && cell.rect.minX < width { cells.append(cell) }
            }
            first = end
        }
        return cells
    }

    private func velocityLane(unit: Double, height: Double, width: Double) -> some View {
        let cells = velocityCells(unit: unit, height: height, width: width)
        let visible = CGRect(x: keyWidth, y: 0, width: max(0, width - keyWidth), height: height)
        let resolved = accent.resolve(in: environment)
        let luminance = 0.2126 * resolved.linearRed + 0.7152 * resolved.linearGreen + 0.0722 * resolved.linearBlue
        return Canvas { context, _ in
            context.fill(Path(CGRect(x: 0, y: 0, width: width, height: 1)), with: .color(border))
            context.fill(Path(CGRect(x: keyWidth - 1, y: 0, width: 1, height: height)), with: .color(border))
            context.draw(Text("Velocity").font(.system(size: 10, weight: .semibold)),
                         at: CGPoint(x: 6, y: height / 2), anchor: .leading)
            var grid = context
            grid.clip(to: Path(visible))
            paintTimeGrid(grid, bounds: visible, unit: unit)
            for cell in cells {
                grid.fill(Path(roundedRect: cell.rect, cornerRadius: 3),
                          with: .color(headerBackground.mix(with: accent, by: 0.5)))
                VelocityTile.paint(grid, rect: cell.rect, value: velocityStroke?.changes[cell.id] ?? cell.note.velocity,
                                   accent: accent, luminance: luminance, opacity: 1)
            }
        }
        .frame(height: height)
        .overlay(alignment: .topLeading) {
            SoundDeskLiveView {
                Rectangle().fill(accent.opacity(0.85))
                    .frame(width: 1, height: height)
                    .offset(x: x(Double(playhead()), unit) - offset.x)
                    .frame(width: visible.width, height: height, alignment: .topLeading)
                    .clipped()
                    .offset(x: keyWidth)
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .background(headerBackground)
        .contentShape(Rectangle())
        .gesture(velocityGesture(cells: cells, visible: visible))
        .pointerStyle(noteEditsAvailable && velocityStroke != nil ? TimelineClipEdgePointer.style(.resizeUpDown) : nil)
        .accessibilityLabel("Velocity")
        .accessibilityChildren {
            ForEach(cells) { cell in
                Text("Note \(cell.note.pitch) velocity")
                    .accessibilityValue(String(velocityStroke?.changes[cell.id] ?? cell.note.velocity))
                    .accessibilityAdjustableAction { direction in
                        guard noteEditsAvailable, velocityStroke == nil else { return }
                        let value = Int(cell.note.velocity)
                        switch direction {
                        case .increment: commitVelocity([cell], changes: [cell.id: UInt8(min(127, value + 1))])
                        case .decrement: commitVelocity([cell], changes: [cell.id: UInt8(max(1, value - 1))])
                        @unknown default: break
                        }
                    }
            }
        }
        .onChange(of: drawingVelocity) { _, active in
            if !active {
                velocityStroke = nil
                beganVelocityGesture = false
            }
        }
        .onChange(of: unit) { _, _ in velocityStroke = nil }
        .onChange(of: offset.x) { _, _ in velocityStroke = nil }
        .onChange(of: visible) { _, _ in velocityStroke = nil }
        .onChange(of: track.clips) { _, _ in velocityStroke = nil }
        .onDisappear {
            velocityStroke = nil
            beganVelocityGesture = false
        }
    }

    private func velocityGesture(cells: [VelocityCell], visible: CGRect) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($drawingVelocity) { _, active, _ in active = true }
            .onChanged { value in
                guard noteEditsAvailable, !trackingVelocity else { return }
                if !beganVelocityGesture {
                    beganVelocityGesture = true
                    let origin = value.startLocation
                    guard visible.contains(origin), !cells.isEmpty else { return }
                    keyboardFocus.wrappedValue = .editor
                    clipShortcuts = false
                    velocityStroke = VelocityStroke(previous: origin, cells: cells)
                }
                traceVelocity(to: value.location, visible: visible)
            }
            .onEnded { value in
                defer {
                    velocityStroke = nil
                    beganVelocityGesture = false
                }
                guard noteEditsAvailable, velocityStroke != nil else { return }
                traceVelocity(to: value.location, visible: visible)
                if let stroke = velocityStroke { commitVelocity(stroke.cells, changes: stroke.changes) }
            }
    }

    private func traceVelocity(to point: CGPoint, visible: CGRect) {
        guard var stroke = velocityStroke else { return }
        for cell in stroke.cells {
            let bounds = visible.intersection(cell.rect)
            guard !bounds.isEmpty, let y = VelocityTile.exitY(from: stroke.previous, to: point, in: bounds) else { continue }
            stroke.changes[cell.id] = VelocityTile.velocity(at: y, in: cell.rect)
        }
        stroke.previous = point
        velocityStroke = stroke
    }

    private func commitVelocity(_ cells: [VelocityCell], changes: [NoteID: UInt8]) {
        var groups: [UUID: [Note]] = [:]
        let assets = Dictionary(uniqueKeysWithValues: track.clips.map { ($0.id, $0.assetId) })
        for cell in cells {
            let note = cell.note
            guard let velocity = changes[cell.id], velocity != note.velocity,
                  assets[cell.clip] == cell.asset else { continue }
            groups[cell.clip, default: []].append(.init(id: note.id, startTick: note.startTick,
                lengthTicks: note.lengthTicks, pitch: note.pitch, velocity: velocity))
        }
        if !groups.isEmpty {
            edit(track.clips.compactMap { clip in
                groups[clip.id].map { Changes(clip: clip.id, notes: $0, preserveOverlaps: true) }
            })
        }
    }

    var body: some View {
        let noteFocus = keyboardFocus.wrappedValue == .editor && !clipShortcuts
        let target: EditTarget? = noteFocus ? noteEditTarget : nil
        editorContent
        .pointerStyle(noteDragPointer)
        .focusable()
        .focusEffectDisabled()
        .focused(keyboardFocus, equals: .editor)
        .focusedValue(\.soundDeskFocusedEditTarget, target)
        .background {
            WorkspaceZoomInput(modifierKeysChanged: { flags in
                if let drag = noteDrag { updateNotes(drag.movement, unit: drag.unit, flags: flags) }
                updateDrawPreview(bypass: flags.contains(.shift))
            }, cancelGesture: cancelEditorGesture, delete: deleteKey) { _, _ in false }
        }
        .onChange(of: track.id) { _, _ in
            _ = cancelGridGesture()
            _ = cancelNoteGesture()
            _ = cancelClipGesture(restoreSelection: false)
            stopAudition()
            releasedDraw = nil
            releasedGap = nil
            releasedNoteDrag = nil
            selection.removeAll()
            velocityAdjustment = nil
            velocityStroke = nil
            trackingVelocity = false
            focusedPianoKey = nil
            clipShortcuts = false
            drawVelocity = SoundDeskDefaults.shared.midiDrawVelocity
            draw = false
        }
        .onChange(of: clipControls.cancellation) { _, _ in _ = cancelEditorGesture() }
        .onChange(of: shiftHeld) { _, _ in updatePointerModifiers() }
        .onChange(of: optionHeld) { _, _ in updatePointerModifiers() }
        .onChange(of: noteFocus, initial: true) { _, active in noteClipboardFocused = active }
        .onChange(of: keyboardFocus.wrappedValue) { previous, current in
            if previous == .editor && current != .editor {
                clipShortcuts = false
                velocityStroke = nil
                _ = cancelGridGesture()
                _ = cancelNoteGesture()
            }
        }
        .onChange(of: editable) { _, active in if !active { _ = cancelEditorGesture() } }
        .onChange(of: pendingNote) { _, _ in
            settleReleasedNotes(available: Set(editableNoteIDs))
        }
        .onChange(of: draggingClip) { _, active in
            if !active {
                _ = cancelClipGesture()
                clipGestureCancelled = false
            }
        }
        .onKeyPress(.escape, action: releaseAuditionOnEscape)
        .onDisappear {
            viewportAttached = false
            noteClipboardFocused = false
            trackingVelocity = false
            stopAudition()
            _ = cancelEditorGesture()
        }
        .onChange(of: appearsActive) { _, active in
            if !active {
                velocityAdjustment = nil
                stopAudition()
                _ = cancelEditorGesture()
            }
        }
        .onChange(of: selection) { _, _ in velocityAdjustment = nil }
        .onChange(of: transportPlaying) { _, active in
            if active {
                stopAudition()
                if let drag = noteDrag { updateNotes(drag.movement, unit: drag.unit) }
            } else if noteDrag?.livePitch != nil {
                _ = cancelNoteGesture()
            }
        }
        .onChange(of: projectID) { _, _ in
            releasedDraw = nil
            releasedGap = nil
            releasedNoteDrag = nil
            _ = cancelEditorGesture()
        }
        .onChange(of: auditionEnabled) { _, enabled in if !enabled { stopAudition() } }
#if WORKFLOW_EVIDENCE
        .onChange(of: selection, initial: true) { _, notes in
            workflowDisplay?.workflowMIDINoteSelection = Set(notes.map(\.note))
        }
        .onChange(of: noteFocus && noteEditsAvailable, initial: true) { _, ready in
            workflowDisplay?.workflowMIDIDeleteReady = ready
        }
        .onDisappear {
            workflowDisplay?.workflowMIDIDeleteReady = false
            workflowDisplay?.workflowMIDINotePoints = [:]
        }
#endif
#if os(iOS)
        .onKeyPress(keys: [.delete, .deleteForward], phases: .down) { press in
            deleteKey(unmodified: press.modifiers.isEmpty) ? .handled : .ignored
        }
#endif
        .onChange(of: draggingGrid) { _, active in
            if !active {
                _ = cancelGridGesture()
                gridGestureCancelled = false
            }
        }
        .onChange(of: draggingNote) { _, active in
            if !active {
                _ = cancelNoteGesture()
                noteGestureCancelled = false
            }
        }
        .onChange(of: editableNoteIDs) { _, ids in
            settleReleasedNotes(available: Set(ids))
        }
    }

    private var editableNoteIDs: [NoteID] {
        entries.flatMap { entry in
            entry.time.editableNotes(entry.pattern.notes).map { NoteID(clip: entry.id, note: $0.id) }
        }
    }

    private func releaseAuditionOnEscape() -> KeyPress.Result {
        if playheadDrag.cancel() || cancelEditorGesture() { return .handled }
        stopAudition()
        return .ignored
    }

    private var pendingNoteDrag: NoteDrag? {
        guard let pendingNote, let releasedNoteDrag,
              releasedNoteDrag.preview.first?.notes.first?.id == pendingNote else { return nil }
        return releasedNoteDrag
    }

    private func settleReleasedNotes(available: Set<NoteID>) {
        if let releasedGap, releasedGap.note.id != pendingNote {
            if let drawn = available.first(where: { $0.note == releasedGap.note.id }) { selection = [drawn] }
            self.releasedGap = nil
        }
        if let releasedDraw, releasedDraw.note.id != pendingNote {
            let drawn = NoteID(clip: releasedDraw.entry.id, note: releasedDraw.note.id)
            if available.contains(drawn) { selection = [drawn] }
            self.releasedDraw = nil
        }
        if let releasedNoteDrag, pendingNoteDrag == nil {
            if let copies = releasedNoteDrag.copySelection, copies.isSubset(of: available) { selection = copies }
            self.releasedNoteDrag = nil
        }
        selection.formIntersection(available)
    }

    private func toolbar(compact: Bool) -> some View {
        EditorToolbar {
            Picker("Mode", selection: $draw) {
                Text("Edit").tag(false)
                Text("Draw").tag(true)
            }
            .pickerStyle(.segmented).labelsHidden().frame(width: 105, alignment: .leading)
            Button("Delete Notes", systemImage: "trash") { deleteNotes(selection) }
                .labelStyle(.iconOnly).tint(.primary).disabled(!noteEditsAvailable || selection.isEmpty)
            Divider().frame(height: 16)
            EditorEditMenu(items: noteActions(ids: selection, destination: activeClip?.id))
            Toggle(isOn: $auditionEnabled) { Label("Audition Notes", systemImage: "headphones") }
                .toggleStyle(.button).labelStyle(.iconOnly).help("Audition Notes")
            Spacer(minLength: 4)
            FitZoomControls(
                fitLabel: "Fit Clip", fitEnabled: activeClip != nil, accent: accent,
                vertical: .init(value: $savedViewport.noteHeight, range: 0.5...2, label: "Note height", increment: 0.05),
                horizontal: .init(value: $savedViewport.zoom, range: zoomRange, label: "Piano roll zoom"),
                compact: compact
            ) { fitRequest.wrappedValue = activeClip?.id }
        }
    }

    private var midiOptions: some View {
        VStack(alignment: .leading, spacing: 0) {
            EditorSidebarHeader(title: "MIDI Options") { EmptyView() }
            Rectangle().fill(border).frame(height: 1)
            ScrollView {
                EditorOptionsGroup(title: "General", background: headerBackground, border: border) {
                    if let options {
                        EditorOptionRow(title: "Root", border: border, labelWidth: nil) {
                            let names = ["Off", "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"]
                            EditorOptionMenu(title: "Root", selection: options.root ?? -1,
                                             choices: names.enumerated().map { .init(id: $0.offset - 1, name: $0.element) }) { root in
                                changeScale(\.root, to: root < 0 ? nil : root)
                            }
                            .disabled(!noteEditsAvailable || trackingVelocity)
                        }
                        EditorOptionRow(title: "Scale", border: border, labelWidth: nil, labelEnabled: options.root != nil) {
                            EditorOptionMenu(title: "Scale", selection: options.scale,
                                             choices: scales.map { .init(id: $0.id, name: $0.name) }) { scale in
                                changeScale(\.scale, to: scale)
                            }
                            .disabled(options.root == nil || !noteEditsAvailable || trackingVelocity)
                        }
                        EditorOptionRow(title: nil, border: border) {
                            Toggle("Snap to scale", isOn: Binding(get: { options.snap }, set: { snap in
                                changeScale(\.snap, to: snap)
                            }))
                            .disabled(options.root == nil || !noteEditsAvailable || trackingVelocity)
                        }
                    }
                    velocityControl
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background { OverlayScrollers().accessibilityHidden(true) }
            }
        }
        .font(.caption)
        .controlSize(.small)
        .background(headerBackground)
    }

    private func changeScale<Value: Equatable>(_ field: WritableKeyPath<SoundDeskProject.Track.MIDIInput, Value>,
                                               to value: Value) {
        guard noteEditsAvailable, !trackingVelocity, var next = options, next[keyPath: field] != value else { return }
        next[keyPath: field] = value
        editScale(next)
    }

    private func fit(width: Double, base: Double, y: CGFloat? = nil) {
        guard let clip = activeClip else {
            zoom = 0
            scroll.scrollTo(x: 0, y: y ?? offset.y)
            return
        }
        let span = ClipPatternTime(clip: clip, clock: clock).firstSpan
        let fitted = width / max(1, span.upperBound - span.lowerBound)
        let target = CGPoint(x: x(Double(clip.startFrame), fitted), y: y ?? offset.y)
        let newZoom = log2(fitted / base)
        // A pending restore can overwrite a scroll sent with the previous note layout.
        fittedPosition = zoom == newZoom ? nil : target
        zoom = newZoom
        scroll.scrollTo(x: target.x, y: target.y)
    }

    private func centeredPitchOffset(height: Double) -> CGFloat {
        let notes = entries.first(where: { $0.id == activeClip?.id })?.pattern.notes
            ?? entries.flatMap(\.pattern.notes)
        let pitches = notes.map { Double($0.pitch) }
        let center = ((pitches.min() ?? 54) + (pitches.max() ?? 74)) / 2
        let halfHeight = max(0, height - top) / 2
        return max(0, (127.5 - center) * pitchHeight - halfHeight)
    }

    private func x(_ frame: Double, _ unit: Double) -> Double { frame * unit }
    private func frame(_ x: Double, _ unit: Double) -> Double { x / unit }

    private func pianoContentWidth(unit: Double, viewport: Double) -> Double {
        let end = max(trackLength, Double(clipDrag.preview?.clips.map(\.endFrame).max() ?? 0))
        return max(viewport + offset.x, end * unit)
    }

    private func roll(unit: Double, viewport: CGSize) -> some View {
        let baseWidth = max(1, viewport.width - keyWidth)
        let width = pianoContentWidth(unit: unit, viewport: baseWidth)
        let height = pitchHeight * 128
        let visible = frame(offset.x, unit)..<frame(offset.x + baseWidth, unit)
        let original = entries.filter { entry in
            entry.id == noteDrag?.anchor.clip || entry.id == clipDrag.movingClip ||
                entry.id == edgeDrag?.clip.id || intersects(entry, visible)
        }
        let clips = clipDrag.preview.map { result in
            entries(for: result.clips, previewPatterns: result.midiPatterns).filter { intersects($0, visible) }
        } ?? original
        let highlighted = noteDrag?.copySelection ?? pendingNoteDrag?.copySelection ?? selection
        return ZStack(alignment: .topLeading) {
            rollGrid(unit: unit, width: width, viewport: viewport)
            Color.clear.frame(width: width, height: height).contentShape(Rectangle())
                .highPriorityGesture(gridGesture(unit: unit))
                .offset(x: keyWidth, y: top)
            repeatedNotes(clips, visible: visible, unit: unit)
            if editable && (!commandHeld && !draw || edgeDrag?.kind == .trim) {
                ForEach(original) { entry in
                    clipEdgeTargets(entry, unit: unit, height: height, kind: .trim)
                        .offset(x: keyWidth, y: top)
                }
            }
            ForEach(clips) { entry in
                let activeDraw = drawing(in: entry)
                let provisional = activeDraw != nil || releasedPreview(in: entry) != nil ||
                    pendingNoteDrag?.preview.contains(where: { $0.clip == entry.id }) == true
                ForEach(displayNotes(entry)) { note in
                    let anchor = noteDrag?.anchor == NoteID(clip: entry.id, note: note.id)
                    if note.id != activeDraw?.note.id, let rect = noteRect(note, in: entry, unit: unit),
                       anchor || (rect.maxX >= offset.x && rect.minX <= offset.x + viewport.width) {
                        noteButton(note, entry: entry, rect: rect, unit: unit,
                                   selected: highlighted.contains(NoteID(clip: entry.id, note: note.id)))
                            .offset(x: keyWidth + rect.minX, y: top + rect.minY)
                            .allowsHitTesting(anchor || (!clipControls.active && (!draw || !editable) && !provisional))
                            .accessibilityHidden(provisional)
                    }
                }
            }
            if let gap = gapPreview {
                let left = x(Double(gap.start), unit)
                let width = x(Double(gap.end), unit) - left
                Rectangle()
                    .strokeBorder(accent, lineWidth: 1)
                    .frame(width: width, height: height)
                    .offset(x: keyWidth + left, y: top)
                    .allowsHitTesting(false).accessibilityHidden(true)
                RoundedRectangle(cornerRadius: 2)
                    .fill(accent.opacity(0.55))
                    .frame(width: width, height: pitchHeight - 2)
                    .offset(x: keyWidth + left, y: top + Double(127 - gap.note.pitch) * pitchHeight + 1)
                    .allowsHitTesting(false).accessibilityHidden(true)
            } else if let drag = gridDrag, drag.drawing != nil || drag.moved {
                let rect = drag.drawing.flatMap { noteRect($0.note, in: $0.entry, unit: unit) } ?? drag.rect
                Rectangle().fill(accent.opacity(drag.drawing == nil ? 0.15 : 0.55))
                    .overlay { Rectangle().strokeBorder(accent, lineWidth: 1) }
                    .frame(width: rect.width, height: rect.height)
                    .offset(x: keyWidth + rect.minX, y: top + rect.minY)
                    .allowsHitTesting(false).accessibilityHidden(true)
            }
            keyboard()
                .offset(x: offset.x, y: top)
            header(clips, original: original, unit: unit, width: viewport.width)
            Rectangle().fill(border).frame(width: 1, height: viewport.height)
                .offset(x: offset.x + keyWidth - 1, y: offset.y)
                .allowsHitTesting(false).accessibilityHidden(true)
            SoundDeskLiveView {
                let cursor = keyWidth + x(Double(playhead()), unit)
                let band = TimelineRulerMetrics.loopBandHeight
                if (keyWidth + offset.x..<offset.x + viewport.width).contains(cursor) {
                    VStack(spacing: 0) {
                        Image(systemName: "triangle.fill").font(.system(size: 9)).rotationEffect(.degrees(180))
                        Rectangle().fill(accent.opacity(0.85)).frame(width: 1)
                    }
                        .foregroundStyle(accent)
                        .frame(width: 10, height: max(0, viewport.height - band))
                        .offset(x: cursor + 0.5 - 5, y: offset.y + band)
                        .allowsHitTesting(false).accessibilityHidden(true)
                }
            }
        }
        .frame(width: width + keyWidth, height: height + top, alignment: .topLeading)
        .coordinateSpace(.named("Piano roll"))
    }

    private func intersects(_ entry: Entry, _ visible: Range<Double>) -> Bool {
        Double(entry.clip.startFrame) < visible.upperBound && Double(entry.clip.endFrame) > visible.lowerBound
    }

    private func rollGrid(unit: Double, width: Double, viewport: CGSize) -> some View {
        Canvas { context, size in
            let startX = keyWidth + offset.x
            let stopX = min(keyWidth + width, startX + viewport.width)
            let topY = offset.y + top
            let bottomY = min(size.height, offset.y + viewport.height)
            guard stopX > startX, bottomY > topY else { return }
            for row in 0..<128 {
                let y = Double(row) * pitchHeight + top
                guard y + pitchHeight >= topY, y <= bottomY else { continue }
                let pitch = 127 - row
                let rowRect = CGRect(x: startX, y: y, width: stopX - startX, height: pitchHeight)
                if !inScale(pitch) {
                    context.fill(Path(rowRect), with: .color(palette?.background ?? Color.soundDeskWindowBackground))
                } else if isBlack(pitch) {
                    context.fill(Path(rowRect), with: .color(.primary.opacity(0.04)))
                }
                context.fill(Path(CGRect(x: startX, y: y, width: stopX - startX, height: 1)), with: .color(border))
            }
            paintTimeGrid(context, bounds: CGRect(x: startX, y: topY, width: stopX - startX,
                                                  height: bottomY - topY), unit: unit)
        }
        .allowsHitTesting(false).accessibilityHidden(true)
    }

    private func paintTimeGrid(_ context: GraphicsContext, bounds: CGRect, unit: Double) {
        let ticks = clock.ticks(scale: unit * Double(sampleRate), offset: offset.x, width: bounds.width)
        for tick in ticks {
            let line = CGRect(x: bounds.minX + tick.x + 0.5, y: bounds.minY, width: 1, height: bounds.height)
            context.fill(Path(line), with: .color(tick.isBar ? border : border.opacity(tick.isBeat ? 0.85 : 0.64)))
        }
    }

    private func header(_ clips: [Entry], original: [Entry], unit: Double, width: CGFloat) -> some View {
        let scale = unit * Double(sampleRate)
        let headerWidth = max(1, width - keyWidth)
        let grid = TimelineGrid(clock: clock, scale: scale, offset: offset.x, viewport: headerWidth, palette: palette)
        return ZStack(alignment: .topLeading) {
            Rectangle().fill(headerBackground).frame(width: width, height: top)
                .offset(x: offset.x)
            EditorRuler(label: "MIDI ruler", grid: grid, clock: clock, framesPerPoint: 1 / unit,
                                limit: frameLimit, border: border, loopRange: $loopRange, shiftHeld: $shiftHeld,
                                loopEnabled: $loopEnabled, loopTint: loopTint, seek: seek, playheadDrag: $playheadDrag)
                .offset(x: keyWidth + offset.x)
            clipHeaderStrip(clips, original: original, unit: unit, width: headerWidth)
                .offset(x: keyWidth + offset.x, y: rulerHeight)
            Rectangle().fill(headerBackground).frame(width: keyWidth, height: top).offset(x: offset.x)
            Rectangle().fill(border).frame(width: width, height: 1).offset(x: offset.x, y: top - 1)
                .allowsHitTesting(false)
        }
        .offset(y: offset.y)
    }

    private func keyboard() -> some View {
        let keys = pianoKeys
        let auditionAvailable = canAuditionPianoKeys
        return Canvas { context, _ in
            let white = palette?.color("piano_white_key") ?? Color(white: (colorScheme == .dark ? 218 : 253) / 255.0)
            let black = palette?.color("piano_black_key") ?? Color(white: (colorScheme == .dark ? 26 : 33) / 255.0)
            let whitePressed = palette?.color("piano_white_key_pressed")
            let blackPressed = palette?.color("piano_black_key_pressed")
            let text = palette?.color("piano_key_label") ?? Color(white: (colorScheme == .dark ? 37 : 59) / 255.0)
            for pitch in PianoKeyboard.pitches where !PianoKeyboard.isBlack(pitch) {
                let y = rowY(pitch)
                let key = keys.keyBounds(pitch)
                let inScale = inScale(pitch)
                let fill = inScale ? white : Color(white: 155 / 255.0)
                let pressed = (inScale ? whitePressed : nil) ?? fill.mix(with: accent, by: 0.45)
                context.fill(Path(key), with: .color(auditionPitch == UInt8(pitch) ? pressed : fill))
                context.fill(Path(CGRect(x: 0, y: key.minY, width: keyWidth, height: 1)),
                             with: .color(Color(white: 104 / 255.0)))
                if pitch % 12 == 0 {
                    context.draw(Text(MIDIPitch.name(pitch))
                        .font(.system(size: min(12, pitchHeight - 1))).foregroundStyle(text),
                                 at: CGPoint(x: keyWidth - 5, y: y + pitchHeight / 2), anchor: .trailing)
                }
            }
            for pitch in PianoKeyboard.pitches where PianoKeyboard.isBlack(pitch) {
                let key = keys.keyBounds(pitch)
                let inScale = inScale(pitch)
                let fill = inScale ? black : Color(white: 68 / 255.0)
                let pressed = (inScale ? blackPressed : nil) ?? fill.mix(with: accent, by: 0.45)
                context.fill(Path(key), with: .color(auditionPitch == UInt8(pitch) ? pressed : fill))
            }
        }
        .frame(width: keys.width, height: keys.height)
        .contentShape(Rectangle())
        .gesture(DragGesture(minimumDistance: 0)
            .onChanged { drag in
                guard canAuditionPianoKeys else { return }
                previewPitch(keys.pitch(at: drag.location), held: true)
            }
            .onEnded { _ in endAudition() })
        .clipped()
        .accessibilityChildren {
            ZStack(alignment: .topLeading) {
                ForEach(PianoKeyboard.pitches.reversed(), id: \.self) { pitch in
                    let key = keys.keyBounds(pitch)
                    Button(MIDIPitch.spokenName(pitch)) {
                        guard canAuditionPianoKeys else { return }
                        previewPitch(pitch, held: false)
                    }
                    .disabled(!auditionAvailable)
                    .frame(width: key.width, height: key.height)
                    .position(x: key.midX, y: key.midY)
                    .accessibilitySortPriority(Double(pitch))
                    .accessibilityFocused($focusedPianoKey, equals: pitch)
                }
            }
            .frame(width: keys.width, height: keys.height)
        }
        .accessibilityLabel("Piano Keyboard")
        .accessibilityHint("Turn on Audition Notes and stop playback to hear the keys.")
    }

    private func clipHeaderStrip(_ clips: [Entry], original: [Entry], unit: Double, width: CGFloat) -> some View {
        let size = CGSize(width: width, height: headerHeight)
        return ZStack(alignment: .topLeading) {
            Color.clear.frame(width: width, height: headerHeight).contentShape(Rectangle())
                .gesture(clipMarqueeGesture(unit: unit, size: size).exclusively(
                    before: createPatternTap(unit: unit).exclusively(before: emptyHeaderTap(unit: unit))))
                .accessibilityHidden(true)
            ForEach(clips) { entry in
                clipHeader(entry, unit: unit)
                    .offset(x: x(Double(entry.clip.startFrame), unit) - offset.x)
            }
            if let gap = gapPreview {
                let left = x(Double(gap.start), unit)
                Text("MIDI pattern")
                    .font(.caption2.weight(.semibold))
                    .lineLimit(1)
                    .padding(.horizontal, 4)
                    .frame(width: x(Double(gap.end), unit) - left, height: headerHeight, alignment: .leading)
                    .background(accent.opacity(0.35))
                    .clipped()
                    .offset(x: left - offset.x)
                    .allowsHitTesting(false).accessibilityHidden(true)
            }
            ForEach(original) { entry in
                clipTitleTarget(entry, unit: unit)
                    .offset(x: x(Double(entry.clip.startFrame), unit) - offset.x)
                if editable {
                    clipEdgeTargets(entry, unit: unit, height: headerHeight, kind: .repeat)
                        .offset(x: -offset.x)
                }
            }
            if let rect = clipDrag.rectangle {
                Rectangle().fill(accent.opacity(0.15))
                    .overlay { Rectangle().strokeBorder(accent, lineWidth: 1) }
                    .frame(width: rect.width, height: rect.height)
                    .offset(x: rect.minX - offset.x, y: rect.minY)
                    .allowsHitTesting(false).accessibilityHidden(true)
            }
        }
        .frame(width: width, height: headerHeight, alignment: .topLeading)
        .contentShape(Rectangle())
        .clipped()
        .coordinateSpace(.named(Self.headerCoordinates))
    }

    private func clipHeader(_ entry: Entry, unit: Double) -> some View {
        let width = max(1, Double(entry.clip.lengthFrames) * unit)
        let leading = min(width, firstCycleWidth(entry, unit: unit))
        let selected = clipControls.selection.ids.contains(entry.id)
        let moving = clipDrag.preview != nil && clipDrag.request?.clips.contains { $0.id == entry.id } == true
        let tint = clipColor(entry.clip)
        return Text(entry.clip.name).font(.caption.weight(.semibold)).lineLimit(1)
            .padding(.horizontal, 6).frame(maxWidth: .infinity, alignment: .leading)
            .frame(width: leading, height: headerHeight)
            .frame(width: width, alignment: .leading)
            .background {
                HStack(spacing: 0) {
                    tint.opacity(selected ? 0.33 : 0.20).frame(width: leading)
                    tint.opacity(0.12).frame(width: width - leading)
                }
            }
            .overlay {
                Rectangle().strokeBorder(moving ? accent : tint.opacity(selected ? 0.8 : 0.42),
                    style: .init(lineWidth: moving ? 2 : 1, dash: moving ? [4, 3] : []))
            }
            .allowsHitTesting(false).accessibilityHidden(true)
    }

    private func firstCycleWidth(_ entry: Entry, unit: Double) -> CGFloat {
        max(0, (entry.time.firstSpan.upperBound - Double(entry.clip.startFrame)) * unit)
    }

    private func clipTitleTarget(_ entry: Entry, unit: Double) -> some View {
        let selected = clipControls.selection.ids.contains(entry.id)
        let cursor: SoundDeskCursor = clipDrag.movingClip == nil ? .openHand : optionHeld ? .dragCopy : .closedHand
        return Color.clear.frame(width: firstCycleWidth(entry, unit: unit), height: headerHeight)
            .contentShape(Rectangle())
            .pointerStyle(editable ? TimelineClipEdgePointer.style(cursor) : nil)
            .onTapGesture { selectClipTitle(entry.clip) }
            .gesture(clipTitleGesture(entry.clip, unit: unit))
            .contextMenu {
                TimelineClipMenuItems(context: true,
                    label: { $0 == .mute && entry.clip.muted == true ? "Enable" : $0.label },
                    enabled: { editable && canClipCommand($0, entry.clip) },
                    perform: { action in
                        focusClipStrip()
                        clipCommand(action, entry.clip)
                    })
            }
            .accessibilityLabel(entry.clip.name)
            .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
            .accessibilityAction { selectClipTitle(entry.clip) }
    }

    private func selectClipTitle(_ clip: Clip) {
        guard editable, appearsActive else { return }
        focusClipStrip()
        selectClip(clip)
    }

    private func selectAllNotes() {
        selection = Set(editableNoteIDs)
    }

    private func deleteKey(unmodified: Bool) -> Bool {
        guard unmodified, keyboardFocus.wrappedValue == .editor, noteEditsAvailable,
              SoundDeskEvent.pressedMouseButtons == 0 else { return false }
        if clipShortcuts {
            guard let clip = track.clips.first(where: { clipControls.selection.ids.contains($0.id) }),
                  canClipCommand(.delete, clip) else { return false }
            clipCommand(.delete, clip)
        } else {
            guard !selection.isEmpty else { return false }
#if WORKFLOW_EVIDENCE
            workflowDisplay?.workflowMIDIDeleted = Set(selection.map(\.note))
#endif
            deleteNotes(selection)
        }
        return true
    }

    private func focusClipStrip() {
        clipShortcuts = true
        keyboardFocus.wrappedValue = .editor
        noteClipboardFocused = false
        selection.removeAll()
        endAudition()
    }

    private func focusNoteGrid() {
        clipShortcuts = false
        keyboardFocus.wrappedValue = .editor
        noteClipboardFocused = true
    }

    private func clipTitleGesture(_ clip: Clip, unit: Double) -> some Gesture {
        DragGesture(minimumDistance: 3, coordinateSpace: .global)
            .updating($draggingClip) { _, active, _ in active = true }
            .onChanged { value in
                guard !clipGestureCancelled, editable, appearsActive else { return }
                if clipDrag.movingClip == nil {
                    let extending = shiftHeld || modifiers.contains(.command) && !optionHeld
                    guard clipDrag.beginMove(clip.id, at: offset.x, geometry: clipGeometry(unit),
                                             extending: extending, controls: clipControls) else { return }
                    focusClipStrip()
                }
                updateClipPlacement(translation: value.translation.width)
            }
            .onEnded { value in
                guard clipDrag.movingClip != nil, !clipGestureCancelled, editable, appearsActive else { return }
                let flags = releaseModifiers
                clipDrag.finishMove(translation: value.translation.width, offset: offset.x,
                                    free: flags.contains(.shift), copy: flags.contains(.option), controls: clipControls)
            }
    }

    private func clipMarqueeGesture(unit: Double, size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 3, coordinateSpace: .named(Self.headerCoordinates))
            .updating($draggingClip) { _, active, _ in active = true }
            .onChanged { value in
                guard !clipGestureCancelled, editable, appearsActive else { return }
                if !clipDrag.selecting {
                    guard !modifiers.contains(.command),
                          clipDrag.beginMarquee(at: value.startLocation, offset: offset.x, size: size,
                                               pointsPerFrame: unit, clips: track.clips, toggles: shiftHeld,
                                               controls: clipControls) else { return }
                    focusClipStrip()
                }
                updateClipMarquee(to: value.location)
            }
            .onEnded { value in
                guard clipDrag.selecting, !clipGestureCancelled, editable, appearsActive else { return }
                updateClipMarquee(to: value.location)
                clipDrag.end(clipControls)
            }
    }

    private func emptyHeaderTap(unit: Double) -> some Gesture {
        SpatialTapGesture(coordinateSpace: .named(Self.headerCoordinates)).onEnded { value in
            guard editable, appearsActive,
                  let point = EditorClipGestures.emptyPoint(value.location, offset: offset.x,
                                                                    pointsPerFrame: unit, clips: track.clips) else { return }
            focusClipStrip()
            if !shiftHeld && !modifiers.contains(.command) { clipControls.select(.init(ids: [], primary: nil)) }
            let limit = max(frameLimit, track.clips.map(\.endFrame).max() ?? 0)
            seek(clock.framePlacement(frame(point.x, unit), within: 0...limit,
                                      scale: unit * Double(sampleRate), snap: !shiftHeld).frame)
        }
    }

    private func createPatternTap(unit: Double) -> some Gesture {
        SpatialTapGesture(count: 2, coordinateSpace: .named(Self.headerCoordinates)).onEnded { value in
            let flags = releaseModifiers
            guard editable, appearsActive, !clipControls.active, !flags.contains(.control),
                  clipControls.createPattern(value.location.x + offset.x, unit * Double(sampleRate),
                                             flags.contains(.shift)) else { return }
            focusClipStrip()
        }
    }

    private func updateClipMarquee(to point: CGPoint? = nil) {
        clipDrag.updateMarquee(to: point, offset: offset.x, clips: track.clips, controls: clipControls)
    }

    private func clipGeometry(_ unit: Double) -> TimelineClipSnapGeometry {
        .init(clock: clock, scale: unit * Double(sampleRate), sampleRate: sampleRate)
    }

    private func clipEdgeTargets(_ entry: Entry, unit: Double, height: CGFloat,
                                 kind: TimelineClipPlacement.Edge.Kind) -> some View {
        let width = Double(entry.clip.lengthFrames) * unit
        let header = kind == .repeat
        let grip = min(6, width / 4, header ? width : firstCycleWidth(entry, unit: unit))
        let hasTrailingEdge = header || entry.time.firstSpan.upperBound >= Double(entry.clip.endFrame)
        return ForEach(hasTrailingEdge ? [true, false] : [true], id: \.self) { left in
            Color.clear.frame(width: grip, height: height).contentShape(Rectangle())
                .pointerStyle(TimelineClipEdgePointer.style(
                    TimelineClipEdgePointer.cursor(for: kind, left: left, option: optionHeld, shift: shiftHeld)))
                .onTapGesture { selectClipTitle(entry.clip) }
                .gesture(clipEdgeGesture(entry.clip, left: left, kind: kind, unit: unit))
                .offset(x: x(Double(entry.clip.startFrame), unit) + (left ? 0 : width - grip))
                .accessibilityHidden(true)
        }
    }

    private func clipEdgeGesture(_ clip: Clip, left: Bool, kind: TimelineClipPlacement.Edge.Kind, unit: Double) -> some Gesture {
        DragGesture(minimumDistance: 3, coordinateSpace: .global)
            .updating($draggingClip) { _, active, _ in active = true }
            .onChanged { value in
                guard !clipGestureCancelled, editable, appearsActive else { return }
                if edgeDrag == nil {
                    guard !clipControls.active else { return }
                    let previous = clipControls.selection.ids
                    let ids = previous.contains(clip.id) || shiftHeld ? previous.union([clip.id]) : [clip.id]
                    let targets = clipControls.moveSources(ids, clip.id).map(\.clip.id)
                    guard !targets.isEmpty else { return }
                    let bounds = kind == .repeat ? clipControls.loopBounds(targets, left)
                        : targets.count == 1 ? clipControls.trimBounds(clip.id, left) : nil
                    edgeDrag = .init(clip: clip, clips: targets, kind: kind, left: left,
                                     geometry: clipGeometry(unit), initialOffset: offset.x, edgeBounds: bounds)
                    clipControls.active = true
                    clipControls.select(.init(ids: ids, primary: clip.id))
                    focusClipStrip()
                }
                edgeDrag?.translation = value.translation
                updateClipPlacement()
            }
            .onEnded { value in
                guard var drag = edgeDrag, !clipGestureCancelled, editable, appearsActive else { return }
                drag.translation = value.translation
                let flags = releaseModifiers
                let edit = drag.edit(offset: offset.x, free: flags.contains(.shift), stretch: flags.contains(.option))
                previewClipEdge(edit)
                if edit.request.delta != 0 { clipControls.commit(.init(tracks: [], clips: [], edge: edit.request)) }
                endClipGesture()
            }
    }

    private func updateClipPlacement(translation: CGFloat? = nil) {
        if let edgeDrag {
            previewClipEdge(edgeDrag.edit(offset: offset.x, free: shiftHeld, stretch: optionHeld))
        } else {
            clipDrag.updateMove(translation: translation, offset: offset.x, free: shiftHeld, copy: optionHeld, controls: clipControls)
        }
    }

    private func previewClipEdge(_ edit: (request: TimelineClipPlacement.Edge, target: Double?)) {
        let placement = edit.request.delta == 0 ? nil : TimelineClipPlacement(tracks: [], clips: [], edge: edit.request)
        clipDrag.updatePreview(placement, controls: clipControls)
        edgeSnap.update(clipDrag.preview != nil || placement == nil ? edit.target : nil)
    }

    private func endClipGesture(restoreSelection: Bool = false) {
        clipDrag.end(clipControls, restoreSelection: restoreSelection)
        edgeDrag = nil
        edgeSnap.reset()
    }

    private func cancelClipGesture(restoreSelection: Bool = true) -> Bool {
        guard edgeDrag != nil || clipDrag.movingClip != nil || clipDrag.selecting else { return false }
        endClipGesture(restoreSelection: restoreSelection)
        clipGestureCancelled = draggingClip
        return true
    }

    private func cancelEditorGesture() -> Bool {
        if velocityStroke != nil {
            velocityStroke = nil
            return true
        }
        if velocityAdjustment != nil {
            velocityAdjustment = nil
            return true
        }
        return cancelGridGesture() || cancelNoteGesture() || cancelClipGesture()
    }

    private func cancelGridGesture() -> Bool {
        guard let drag = gridDrag else { return false }
        gridDrag = nil
        resetNoteSnapFeedback()
        gridGestureCancelled = draggingGrid
        selection = drag.previous
        if drag.drawing != nil || drag.gap != nil { stopAudition() }
        return true
    }

    private func cancelNoteGesture() -> Bool {
        guard noteDrag != nil || auditioningPressedNote else { return false }
        if let drag = noteDrag {
            if drag.livePitch != nil { previewNotePitch(nil) }
            selection = drag.previous
            endNoteDrag()
        }
        noteGestureCancelled = true
        stopAudition()
        return true
    }

    private func endNoteDrag() {
        noteDrag = nil
        resetNoteSnapFeedback()
        clipControls.active = false
        if appearsActive { SoundDeskCursor.arrow.set() }
    }

    private func updatePointerModifiers() {
        updateClipPlacement()
    }

    private func repeatedNotes(_ clips: [Entry], visible: Range<Double>, unit: Double) -> some View {
        Canvas { context, _ in
            for entry in clips where entry.clip.repeat != nil {
                let boundary = entry.time.firstSpan.upperBound
                let start = max(visible.lowerBound, boundary)
                let end = min(visible.upperBound, Double(entry.clip.endFrame))
                guard start < end else { continue }
                let tint = clipColor(entry.clip).opacity(0.3)
                let dimmed = Color.secondary.opacity(0.3)
                let colors = (0..<12).map { inScale($0) ? tint : dimmed }
                let ghost = CGRect(x: keyWidth + x(start, unit), y: top + offset.y,
                                   width: (end - start) * unit, height: pitchHeight * 128 - offset.y)
                context.fill(Path(ghost), with: .color(clipColor(entry.clip).opacity(0.04)))
                for frame in clock.repeatBoundaries(for: entry.clip, pattern: true,
                                                    visible: start..<end, framesPerPoint: 1 / unit) {
                    let line = CGRect(x: keyWidth + x(frame, unit), y: ghost.minY, width: 1, height: ghost.height)
                    context.fill(Path(line), with: .color(border))
                }
                let pattern = Pattern(notes: displayNotes(entry), lengthTicks: entry.pattern.lengthTicks)
                let marks = ClipPattern(midi: pattern).marks(clip: entry.clip, clock: clock,
                      visible: start..<end, framesPerPoint: 1 / unit)
                for mark in marks {
                    let left = max(boundary, mark.startFrame)
                    guard mark.endFrame > left else { continue }
                    let rect = CGRect(x: keyWidth + x(left, unit), y: top + rowY(mark.row),
                                      width: max(1, x(mark.endFrame, unit) - x(left, unit)), height: pitchHeight - 1)
                    context.fill(Path(roundedRect: rect, cornerRadius: 2), with: .color(colors[mark.row % 12]))
                }
            }
        }
        .allowsHitTesting(false).accessibilityHidden(true)
    }

    private func choose(_ clip: Clip) {
        if activeClip?.id != clip.id { selectClip(clip) }
    }

    private func rowY(_ pitch: Int) -> Double { pianoKeys.rowY(pitch) }
    private func isBlack(_ pitch: Int) -> Bool { PianoKeyboard.isBlack(pitch) }

    private func noteRect(_ note: Note, in entry: Entry, unit: Double) -> CGRect? {
        let span = entry.time.firstSpan
        let start = max(span.lowerBound, entry.time.frame(Double(note.startTick)))
        let end = min(span.upperBound, entry.time.frame(Double(note.startTick) + Double(note.lengthTicks)))
        guard start < end else { return nil }
        return CGRect(x: x(start, unit), y: rowY(Int(note.pitch)),
                      width: max(2, (end - start) * unit), height: pitchHeight - 1)
    }

#if WORKFLOW_EVIDENCE
    private func workflowNotePoints(in viewport: CGRect, unit: Double) -> [UUID: CGPoint] {
        guard let entry = entries.first(where: { $0.id == activeClip?.id }) else { return [:] }
        let visible = viewport.intersection(CGRect(x: viewport.minX + keyWidth, y: viewport.minY + top,
                                                   width: viewport.width, height: viewport.height))
        return Dictionary(uniqueKeysWithValues: entry.pattern.notes.compactMap { note in
            guard let rect = noteRect(note, in: entry, unit: unit) else { return nil }
            let shown = rect.offsetBy(dx: visible.minX - offset.x, dy: visible.minY - offset.y).intersection(visible)
            guard shown.width >= 4, shown.height >= 4 else { return nil }
            return (note.id, CGPoint(x: shown.midX, y: shown.midY))
        })
    }
#endif

    private func drawing(in entry: Entry) -> GridDrag.Drawing? {
        guard let drawing = gridDrag?.drawing, drawing.entry.clip == entry.clip else { return nil }
        return drawing
    }

    private func releasedPreview(in entry: Entry) -> [Note]? {
        guard let releasedDraw, releasedDraw.note.id == pendingNote,
              releasedDraw.entry.clip == entry.clip else { return nil }
        return releasedDraw.preview
    }

    private func displayNotes(_ entry: Entry) -> [Note] {
        if let preview = drawing(in: entry)?.preview ?? releasedPreview(in: entry) { return preview }
        let edits = noteDrag?.preview ?? pendingNoteDrag?.preview
        guard let changes = edits?.first(where: { $0.clip == entry.id }) else { return entry.pattern.notes }
        let changed = Set(changes.remove).union(changes.notes.map(\.id))
        return entry.pattern.notes.filter { !changed.contains($0.id) } + changes.notes
    }

    private func noteColor(pitch: Int, clip: Clip) -> Color {
        inScale(pitch) ? clipColor(clip) : .secondary
    }

    private func pressNote(at point: CGPoint, unit: Double) {
        noteGestureCancelled = false
        guard canAuditionPianoKeys, let (entry, note, _) = note(at: point, unit: unit) else { return }
        auditioningPressedNote = true
        previewClipPitch(Int(note.pitch), clip: entry.clip, held: true)
    }

    private func selectNoteForContextMenu(at point: CGPoint, unit: Double) {
        guard noteEditsAvailable, let (entry, note, _) = note(at: point, unit: unit) else { return }
        let id = NoteID(clip: entry.id, note: note.id)
        if !selection.contains(id) {
            choose(entry.clip)
            selection = [id]
        }
        focusNoteGrid()
    }

    private var noteDragPointer: PointerStyle? {
        guard appearsActive, let drag = noteDrag else { return nil }
        return TimelineClipEdgePointer.style(drag.mode.cursor(dragging: true, option: drag.copying))
    }

    private func noteHoverPointer(at point: CGPoint, unit: Double) -> PointerStyle? {
        if let noteDragPointer { return noteDragPointer }
        guard noteEditsAvailable, let (_, _, rect) = note(at: point, unit: unit) else { return nil }
        let mode = MIDINoteDragMode(x: point.x + offset.x - keyWidth - rect.minX, width: rect.width)
        return TimelineClipEdgePointer.style(mode.cursor(dragging: false))
    }

    private func note(at point: CGPoint, unit: Double) -> (Entry, Note, CGRect)? {
        guard !draw, point.x >= keyWidth, point.y >= top else { return nil }
        let local = CGPoint(x: point.x + offset.x - keyWidth, y: point.y + offset.y - top)
        let position = frame(local.x, unit)
        for entry in entries.reversed() where entry.time.firstSpan.contains(position) {
            for note in entry.pattern.notes.reversed() {
                if let rect = noteRect(note, in: entry, unit: unit), rect.contains(local) {
                    return (entry, note, rect)
                }
            }
        }
        return nil
    }

    private func noteButton(_ note: Note, entry: Entry, rect: CGRect, unit: Double, selected: Bool) -> some View {
        let id = NoteID(clip: entry.id, note: note.id)
        let pitch = Int(note.pitch)
        func activate(audition: Bool) {
            focusNoteGrid()
            choose(entry.clip)
            drawVelocity = Int(note.velocity)
            if audition { previewClipPitch(pitch, clip: entry.clip, held: false) }
            if modifiers.contains(.shift) {
                if selection.remove(id) == nil { selection.insert(id) }
            } else if !selection.contains(id) { selection = [id] }
        }
        return Button {
            let event = SoundDeskInput.event?.type
            let pointer = event == .leftMouseDown || event == .leftMouseUp
            if !pointer || !noteGestureCancelled {
                activate(audition: !pointer)
#if WORKFLOW_EVIDENCE
                if pointer { workflowDisplay?.workflowMIDINoteClicks += 1 }
#endif
            }
        } label: {
            RoundedRectangle(cornerRadius: 2)
                .fill(selected ? clipColor(entry.clip) : noteColor(pitch: pitch, clip: entry.clip).opacity(0.72))
                .frame(width: rect.width, height: rect.height)
        }
        .buttonStyle(.plain)
        .help("\(MIDIPitch.name(pitch)) · Velocity \(note.velocity)")
        .accessibilityLabel("\(MIDIPitch.spokenName(pitch)), velocity \(note.velocity)")
        .accessibilityHint(entry.clip.name)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityAction { activate(audition: true) }
        .simultaneousGesture(TapGesture(count: 2).onEnded {
            if editable, !noteGestureCancelled, !modifiers.contains(.shift) {
                edit([Changes(clip: entry.id, remove: [note.id])])
            }
        })
        .contextMenu {
            noteActions(ids: selected ? selection : [id], destination: selected ? activeClip?.id : entry.id)
        }
        .highPriorityGesture(noteGesture(id, entry: entry, rect: rect, unit: unit, pitch: pitch))
    }

    private func noteGesture(_ id: NoteID, entry: Entry, rect: CGRect, unit: Double, pitch: Int) -> some Gesture {
        DragGesture(minimumDistance: 3, coordinateSpace: .named("Piano roll"))
            .updating($draggingNote) { _, active, _ in active = true }
            .onChanged { value in
                guard editable, appearsActive, !noteGestureCancelled, !clipControls.active || noteDrag != nil else { return }
                if noteDrag == nil {
                    let local = value.startLocation.x - keyWidth - rect.minX
                    let mode = MIDINoteDragMode(x: local, width: rect.width)
                    let ids = selection.contains(id) ? selection : [id]
                    notePitchSnap.reset(to: mode == .move ? pitch : nil)
                    noteDrag = NoteDrag(anchor: id, previous: selection, mode: mode,
                                        ids: ids, copies: Dictionary(uniqueKeysWithValues: ids.map { ($0, UUID()) }),
                                        unit: unit)
                    clipControls.active = true
                    selection = ids
                    focusNoteGrid()
                }
                updateNotes(value.translation, unit: unit)
            }
            .onEnded { value in
                guard noteDrag != nil else { return }
                updateNotes(value.translation, unit: unit, flags: releaseModifiers)
                guard let drag = noteDrag else { return }
                endNoteDrag()
                endAudition()
                if !drag.preview.isEmpty {
                    if moveNotes(drag.preview, drag.livePitch?.gesture) { releasedNoteDrag = drag }
                }
                else if drag.livePitch != nil { previewNotePitch(nil) }
                choose(entry.clip)
            }
    }

    private func updateNotes(_ movement: CGSize, unit: Double, flags: SoundDeskEvent.ModifierFlags = SoundDeskEvent.modifierFlags) {
        guard editable, appearsActive, let drag = noteDrag,
              let anchor = entries.first(where: { $0.id == drag.anchor.clip }),
              let anchorNote = anchor.pattern.notes.first(where: { $0.id == drag.anchor.note }) else { return }
        let copy = drag.mode.copiesNotes(option: flags.contains(.option))
        noteDrag?.copying = copy
        drag.mode.cursor(dragging: true, option: copy).set()
        let resize = drag.mode != .move
        let leading = drag.mode == .leading
        let groups = entries.map { entry in
            (entry, entry.pattern.notes.filter { drag.ids.contains(NoteID(clip: entry.id, note: $0.id)) })
        }.filter { !$0.1.isEmpty }
        let anchorTick = Double(anchorNote.startTick + (drag.mode == .trailing ? anchorNote.lengthTicks : 0))
        let anchorFrame = anchor.time.frame(anchorTick)
        var lower = -Double.infinity
        var upper = Double.infinity
        var lowPitch = -127
        var highPitch = 127
        for (entry, notes) in groups {
            for note in notes {
                let start = Int(note.startTick)
                let end = start + Int(note.lengthTicks)
                let edge = drag.mode == .trailing ? end : start
                let minimum = min(entry.bounds.lowerBound, start)
                let maximum = max(entry.bounds.upperBound, end)
                let minTick = drag.mode == .trailing ? start + 1 : minimum
                let maxTick = resize ? (leading ? end - 1 : maximum) : maximum - (end - start)
                let pivot = entry.time.tick(anchorFrame) - Double(edge)
                lower = max(lower, entry.time.frame(pivot + Double(minTick)) - anchorFrame)
                upper = min(upper, entry.time.frame(pivot + Double(maxTick)) - anchorFrame)
                lowPitch = max(lowPitch, -Int(note.pitch))
                highPitch = min(highPitch, 127 - Int(note.pitch))
            }
        }
        guard lower <= upper else { return }
        noteDrag?.movement = movement
        noteDrag?.unit = unit
        let free = flags.contains(.shift)
        let raw = (movement.width / unit).rounded()
        let bounds = (anchorFrame + lower)...(anchorFrame + upper)
        let snapped = clock.snappedGridFrame(anchorFrame + raw, within: bounds,
                                             scale: unit * Double(sampleRate), bypass: free || raw == 0)
        let delta = snapped.frame - anchorFrame
        let pitchDelta = resize ? 0 : min(highPitch, max(lowPitch, -Int((movement.height / pitchHeight).rounded())))
        let anchorPitch = Int(anchorNote.pitch)
        let targetPitch = pitchDelta == 0 ? anchorPitch : scaledPitch(anchorPitch + pitchDelta,
                                                                       bounds: (anchorPitch + lowPitch)...(anchorPitch + highPitch), bypass: free)
        updateNoteSnapFeedback(time: snapped.target, pitch: resize ? nil : targetPitch)
        if !resize { previewClipPitch(targetPitch, clip: anchor.clip, held: true) }
        let adjustedPitch = min(highPitch, max(lowPitch, targetPitch - Int(anchorNote.pitch)))
        var live: MIDIPitchPreview?
        if transportPlaying, !resize, !copy, adjustedPitch != 0, let projectID {
            let notes = groups.flatMap { entry, notes in
                notes.map { MIDIPitchPreview.Note(clip: entry.id, note: $0.id,
                                                          pitch: UInt8(Int($0.pitch) + adjustedPitch)) }
            }
            live = .init(gesture: drag.gesture, project: projectID, track: track.id, notes: notes)
        }
        if live != drag.livePitch {
            previewNotePitch(live)
            noteDrag?.livePitch = live
        }
        noteDrag?.preview = groups.compactMap { entry, notes in
            let tickDelta = Int((entry.time.tick(anchorFrame + delta) - entry.time.tick(anchorFrame)).rounded())
            guard tickDelta != 0 || adjustedPitch != 0 else { return nil }
            let replacements = notes.map { note in
                let start = Int(note.startTick) + (drag.mode == .trailing ? 0 : tickDelta)
                let length = Int(note.lengthTicks) + (resize ? (leading ? -tickDelta : tickDelta) : 0)
                return Note(id: copy ? drag.copies[NoteID(clip: entry.id, note: note.id)] ?? note.id : note.id,
                            startTick: UInt32(max(0, start)), lengthTicks: UInt32(max(1, min(entry.length - start, length))),
                            pitch: UInt8(Int(note.pitch) + adjustedPitch), velocity: note.velocity)
            }
            return Changes(clip: entry.id, remove: copy ? [] : notes.map(\.id), notes: replacements,
                           preserveOverlaps: true)
        }
    }

    private func entry(at point: CGPoint, unit: Double) -> Entry? {
        let at = frame(point.x, unit)
        return entries.first { $0.time.firstSpan.contains(at) && at < $0.time.firstSpan.upperBound && !$0.bounds.isEmpty }
    }

    private func gridGesture(unit: Double) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($draggingGrid) { _, state, _ in state = true }
            .onChanged { value in
                guard appearsActive, !clipControls.active, !gridGestureCancelled else { return }
                let bypass = SoundDeskEvent.modifierFlags.contains(.shift)
                if gridDrag == nil {
                    guard !modifiers.contains(.control) else { return }
                    let gap = beginGapDrawing(at: value.startLocation, unit: unit, bypass: bypass)
                    let drawing = gap == nil ? beginDrawing(at: value.startLocation, unit: unit, bypass: bypass) : nil
                    gridDrag = GridDrag(drawing: drawing, gap: gap, toggle: bypass, previous: selection,
                                        start: value.startLocation, end: value.location)
                    focusNoteGrid()
                }
                gridDrag?.move(to: value.location)
                updateDrawPreview(bypass: bypass)
                if let drag = gridDrag, drag.drawing == nil, drag.gap == nil, drag.moved { selectNotes(in: drag, unit: unit) }
            }
            .onEnded { value in
                guard var drag = gridDrag else { return }
                defer { resetNoteSnapFeedback() }
                drag.move(to: value.location)
                gridDrag = nil
                if let gap = drag.gap {
                    endAudition()
                    guard noteEditsAvailable,
                          let final = gapProjection(drag, gap: gap, bypass: releaseModifiers.contains(.shift)) else { return }
                    noteTimeSnap.update(final.snap)
                    if createGap(.init(track: track.id, frame: final.start, note: final.note)) {
                        releasedGap = final
                    }
                } else if let drawing = drag.drawing {
                    guard noteEditsAvailable, entries.contains(where: { $0.clip == drawing.entry.clip }) else {
                        selection = drag.previous
                        stopAudition()
                        return
                    }
                    let final = drawProjection(drag, drawing: drawing, bypass: releaseModifiers.contains(.shift))
                    noteTimeSnap.update(final.target)
                    releasedDraw = final.drawing
                    endAudition()
                    choose(drawing.entry.clip)
                    edit([Changes(clip: drawing.entry.id, notes: [final.drawing.note])])
                } else if drag.moved {
                    selectNotes(in: drag, unit: unit)
                } else if !drag.toggle {
                    selection.removeAll()
                }
            }
    }

    private func beginGapDrawing(at point: CGPoint, unit: Double, bypass: Bool) -> GridDrag.Gap? {
        guard noteEditsAvailable, modifiers.contains(.command) else { return nil }
        let pitch = pitchAt(point.y, bypass: bypass)
        let scale = unit * Double(sampleRate)
        guard let draft = MIDIGapDraw(frame: frame(point.x, unit), clips: track.clips, clock: clock,
                                             scale: scale, bypass: bypass, pitch: UInt8(pitch),
                                             velocity: UInt8(drawVelocity)),
              let preview = draft.preview(endingAt: nil, scale: scale, bypass: bypass) else { return nil }
        updateNoteSnapFeedback(time: preview.snap, pitch: scaleSnapTarget(pitch, bypass: bypass))
        previewPitch(pitch, held: true)
        return .init(draft: draft, unit: unit, preview: preview)
    }

    private var gapPreview: MIDIGapDraw.Preview? {
        gridDrag?.gap?.preview ?? releasedGap
    }

    private func gapProjection(_ drag: GridDrag, gap: GridDrag.Gap, bypass: Bool) -> MIDIGapDraw.Preview? {
        let target = abs(drag.end.x - drag.start.x) < 0.001 ? nil : frame(drag.end.x, gap.unit)
        return gap.draft.preview(endingAt: target, scale: gap.unit * Double(sampleRate), bypass: bypass)
    }

    private func selectNotes(in drag: GridDrag, unit: Double) {
        var hits = Set<NoteID>()
        for entry in entries {
            for note in entry.pattern.notes where noteRect(note, in: entry, unit: unit)?.intersects(drag.rect) == true {
                hits.insert(NoteID(clip: entry.id, note: note.id))
            }
        }
        selection = drag.toggle ? drag.previous.symmetricDifference(hits) : hits
    }

    private func selectNotesFromTouch(at point: CGPoint, phase: WorkspaceZoom.TouchPhase, unit: Double) {
        let local = CGPoint(x: point.x + offset.x - keyWidth, y: point.y + offset.y - top)
        switch phase {
        case .began:
            guard appearsActive, !clipControls.active, gridDrag == nil, noteDrag == nil else { return }
            gridDrag = GridDrag(toggle: modifiers.contains(.shift), previous: selection,
                                start: local, end: local, touchSelection: true)
            focusNoteGrid()
        case .changed, .ended:
            guard var drag = gridDrag, drag.touchSelection else { return }
            drag.move(to: local)
            if drag.moved { selectNotes(in: drag, unit: unit) }
            gridDrag = phase == .ended ? nil : drag
        case .cancelled:
            if gridDrag?.touchSelection == true { _ = cancelGridGesture() }
        }
    }

    private func beginDrawing(at point: CGPoint, unit: Double, bypass: Bool) -> GridDrag.Drawing? {
        guard noteEditsAvailable, draw || modifiers.contains(.command),
              let entry = entry(at: point, unit: unit) else { return nil }
        let scale = unit * Double(sampleRate)
        let start = entry.time.snappedNoteTick(at: frame(point.x, unit),
                                              within: entry.bounds.lowerBound...(entry.bounds.upperBound - 1),
                                              scale: scale, bypass: bypass)
        let subdivision = entry.time.visibleSubdivisionTicks(at: start.tick, scale: scale)
        let pitch = pitchAt(point.y, bypass: bypass)
        guard let draft = MIDINoteDraw(bounds: entry.bounds, anchorTick: start.tick,
            subdivision: subdivision, pitch: UInt8(pitch), velocity: UInt8(drawVelocity))
        else { return nil }
        updateNoteSnapFeedback(time: start.target, pitch: scaleSnapTarget(pitch, bypass: bypass))
        let note = draft.note(endingAt: nil)
        previewClipPitch(Int(note.pitch), clip: entry.clip, held: true, drawNote: .init(clip: entry.id, note: note.id))
        return .init(entry: entry, draft: draft, unit: unit, anchorSnap: start.target,
                     note: note, preview: drawPreview(for: note, in: entry))
    }

    private func drawPreview(for note: Note, in entry: Entry) -> [Note]? {
        guard let pitch = previewDraw(entry.clip.assetId, note) else { return nil }
        return entry.pattern.notes.filter { $0.pitch != note.pitch && $0.id != note.id } + pitch
    }

    private func updateDrawPreview(bypass: Bool) {
        guard let drag = gridDrag else { return }
        if let gap = drag.gap {
            if let preview = gapProjection(drag, gap: gap, bypass: bypass) {
                noteTimeSnap.update(preview.snap)
                gridDrag?.gap?.preview = preview
            }
            return
        }
        guard let drawing = drag.drawing else { return }
        let projection = drawProjection(drag, drawing: drawing, bypass: bypass)
        noteTimeSnap.update(projection.target)
        if projection.drawing.note != drawing.note { gridDrag?.drawing = projection.drawing }
    }

    private func drawProjection(_ drag: GridDrag, drawing: GridDrag.Drawing, bypass: Bool)
        -> (drawing: GridDrag.Drawing, target: Double?) {
        let bounds = drawing.draft.bounds
        let end = abs(drag.end.x - drag.start.x) < 0.001 ? nil : drawing.entry.time.snappedNoteTick(
            at: frame(drag.end.x, drawing.unit), within: bounds.lowerBound...bounds.upperBound,
            scale: drawing.unit * Double(sampleRate), bypass: bypass)
        let target = end == nil && !bypass ? drawing.anchorSnap : end?.target
        let note = drawing.draft.note(endingAt: end?.tick)
        guard note != drawing.note else { return (drawing, target) }
        var projection = drawing
        projection.note = note
        projection.preview = drawPreview(for: note, in: drawing.entry)
        return (projection, target)
    }

    private func scaleSnapTarget(_ pitch: Int, bypass: Bool) -> Int? {
        !bypass && options?.snap == true && options?.root != nil && inScale(pitch) ? pitch : nil
    }

    private func updateNoteSnapFeedback(time: Double?, pitch: Int?) {
        let reachedTime = noteTimeSnap.reached(time)
        let reachedPitch = notePitchSnap.reached(pitch)
        if reachedTime || reachedPitch { TimelineSnapFeedback<Double>.pulse() }
    }

    private func resetNoteSnapFeedback() {
        noteTimeSnap.reset()
        notePitchSnap.reset()
    }

    private func pitchAt(_ y: Double, bypass: Bool) -> Int {
        scaledPitch(min(127, max(0, 127 - Int(floor(y / pitchHeight)))), bypass: bypass)
    }

    private func inScale(_ pitch: Int) -> Bool {
        guard let options, let root = options.root else { return true }
        let scale = scales.first { $0.id == options.scale }
        return scale?.degrees.contains((pitch - root + 12) % 12) ?? true
    }

    private func scaledPitch(_ pitch: Int, bounds: ClosedRange<Int> = 0...127, bypass: Bool) -> Int {
        guard let options, options.snap, options.root != nil, !bypass else { return pitch }
        return bounds.lazy.filter(inScale).min { abs($0 - pitch) < abs($1 - pitch) } ?? pitch
    }

    private func previewClipPitch(_ pitch: Int, clip: Clip, held: Bool,
                                  drawNote: SoundDeskPlayback.EditorAudition.DrawNote? = nil) {
        previewPitch(MIDIPitch.previewPitch(pitch, transpose: clip.transpose ?? 0), held: held, drawNote: drawNote)
    }

    private func previewPitch(_ pitch: Int, held: Bool, drawNote: SoundDeskPlayback.EditorAudition.DrawNote? = nil) {
        guard auditionEnabled, !transportPlaying, (0...127).contains(pitch) else { return }
        let value = UInt8(pitch)
        guard !held || auditionPitch != value else { return }
        auditionPitch = held ? value : nil
        audition(.init(kind: .note, track: track.id, pitch: value, held: held, drawNote: drawNote))
    }

    private func endAudition() {
        auditioningPressedNote = false
        guard auditionPitch != nil else { return }
        auditionPitch = nil
        releaseAudition()
    }

    private func stopAudition() {
        auditioningPressedNote = false
        auditionPitch = nil
        audition(nil)
    }

    private var noteEditTarget: EditTarget {
        .init(canPerform: { canPerformNoteEdit($0, ids: selection, destination: activeClip?.id) },
              perform: { performNoteEdit($0, ids: selection, destination: activeClip?.id) })
    }

    private var noteEditsAvailable: Bool {
        editable && appearsActive && !clipControls.active && noteDrag == nil && gridDrag == nil
            && !SoundDeskInput.sheet && !SoundDeskInput.modal
    }

    private var noteClipboard: MIDINoteClipboard? {
        guard let clipboard = SoundDeskPasteboard.shared.midiNotes,
              clipboard.project == projectID, !clipboard.notes.isEmpty else { return nil }
        return clipboard
    }

    private func canPerformNoteEdit(_ action: EditAction, ids: Set<NoteID>, destination: UUID?) -> Bool {
        guard noteEditsAvailable else { return false }
        return switch action {
        case .cut, .copy: !ids.isEmpty
        case .paste: noteClipboard != nil && entries.contains { $0.id == destination }
        case .pasteReplace: noteClipboard != nil && !ids.isEmpty
        case .selectAll: true
        }
    }

    private func performNoteEdit(_ action: EditAction, ids: Set<NoteID>, destination: UUID?) {
        SoundDeskPasteboard.shared.refresh()
        guard canPerformNoteEdit(action, ids: ids, destination: destination) else { return }
        focusNoteGrid()
        switch action {
        case .cut, .copy: copyNotes(cut: action == .cut, ids: ids)
        case .paste, .pasteReplace: pasteNotes(replace: action == .pasteReplace, ids: ids, destination: destination)
        case .selectAll: selectAllNotes()
        }
    }

    private func noteActions(ids: Set<NoteID>, destination: UUID?) -> EditorEditItems {
        EditorEditItems(target: .init(
            canPerform: { canPerformNoteEdit($0, ids: ids, destination: destination) },
            perform: { performNoteEdit($0, ids: ids, destination: destination) }
        ), canDelete: { noteEditsAvailable && !ids.isEmpty }) { deleteNotes(ids) }
    }

    private func copyNotes(cut: Bool, ids: Set<NoteID>) {
        var notes = entries.flatMap { entry in
            entry.pattern.notes.filter { ids.contains(NoteID(clip: entry.id, note: $0.id)) }.map { note in
                MIDINoteClipboard.NoteSpan(start: clock.quarter(at: entry.time.frame(Double(note.startTick))),
                    end: clock.quarter(at: entry.time.frame(Double(note.startTick) + Double(note.lengthTicks))),
                    pitch: note.pitch, velocity: note.velocity)
            }
        }
        guard let origin = notes.map(\.start).min() else { return }
        for index in notes.indices {
            notes[index].start -= origin
            notes[index].end -= origin
        }
        if SoundDeskPasteboard.shared.writeNotes(.init(project: projectID, notes: notes)), cut {
            edit(removals(ids))
            selection.subtract(ids)
        }
    }

    private func pasteNotes(replace: Bool, ids: Set<NoteID>, destination: UUID?) {
        guard let clipboard = noteClipboard else { return }
        let entry: Entry
        let frame: Double
        if replace {
            let selected = entries.flatMap { entry in
                entry.pattern.notes.filter { ids.contains(NoteID(clip: entry.id, note: $0.id)) }.map {
                    (entry, max(Double(entry.clip.startFrame), entry.time.frame(Double($0.startTick))))
                }
            }
            guard let first = selected.min(by: { $0.1 < $1.1 }) else { return }
            (entry, frame) = first
        } else {
            guard let target = entries.first(where: { $0.id == destination }) else { return }
            entry = target
            let currentFrame = Double(playhead())
            frame = entry.time.firstSpan.contains(currentFrame) ? currentFrame : Double(entry.clip.startFrame)
        }
        let anchor = clock.quarter(at: frame)
        guard let notes = clipboard.pastedNotes(in: entry.bounds, tickAtOffset: {
            entry.time.tick(clock.frame(at: anchor + $0))
        }) else {
            reportError("Pasted notes do not fit in the editable part of the pattern.")
            return
        }
        var changes = replace ? removals(ids) : []
        if let index = changes.firstIndex(where: { $0.clip == entry.id }) {
            changes[index].notes = notes
            changes[index].preserveOverlaps = true
        } else {
            changes.append(Changes(clip: entry.id, notes: notes, preserveOverlaps: true))
        }
        edit(changes)
        selection = Set(notes.map { NoteID(clip: entry.id, note: $0.id) })
        choose(entry.clip)
    }

    private func removals(_ ids: Set<NoteID>) -> [Changes] {
        Dictionary(grouping: ids, by: \.clip).map { clip, ids in
            Changes(clip: clip, remove: ids.map(\.note))
        }
    }

    private var selectedVelocityEdit: TimelineClipPlacement.MIDIVelocityEdit? {
        guard !selection.isEmpty else { return nil }
        return .init(entries.compactMap { entry in
            let notes = entry.time.editableNotes(entry.pattern.notes).filter {
                selection.contains(NoteID(clip: entry.id, note: $0.id))
            }
            return notes.isEmpty ? nil : Changes(clip: entry.id, notes: notes)
        })
    }

    private var velocityControl: some View {
        let current = selectedVelocityEdit
        let displayed = velocityAdjustment?.value ?? current?.reference ?? drawVelocity
        let label = current == nil ? "Draw velocity" : "Selected note velocity"
        let value = Binding(
            get: { Double(velocityAdjustment?.value ?? current?.reference ?? drawVelocity) },
            set: { next in
                guard noteEditsAvailable, current == selectedVelocityEdit else { return }
                if trackingVelocity {
                    guard let adjustment = velocityAdjustment, adjustment.edit == current else { return }
                    let range = current?.range ?? 1...127
                    velocityAdjustment?.value = min(range.upperBound, max(range.lowerBound, Int(next.rounded())))
                } else {
                    applyVelocity(Int(next.rounded()), to: current)
                }
            }
        )
        return EditorOptionRow(title: "Velocity", border: border, labelWidth: nil) {
            HStack(spacing: 6) {
                ZoomSlider(value: value, range: 1...127, label: label, accent: accent,
                           increment: 1, onEditingChanged: { dragging in
                    if dragging {
                        trackingVelocity = true
                        if noteEditsAvailable {
                            let edit = selectedVelocityEdit
                            velocityAdjustment = .init(edit: edit, value: edit?.reference ?? drawVelocity)
                        }
                    } else if trackingVelocity {
                        trackingVelocity = false
                        let adjustment = velocityAdjustment
                        velocityAdjustment = nil
                        if let adjustment, noteEditsAvailable, selectedVelocityEdit == adjustment.edit {
                            applyVelocity(adjustment.value, to: adjustment.edit)
                        }
                    }
                })
                TransportReadout(label: "\(label) value", value: displayed, dragEnabled: false,
                    editor: .init(text: { String($0) }, parse: { BeatValue.velocity.parse($0).map(Int.init) },
                                  invalidMessage: "Enter a velocity from 1 to 127."),
                    text: { String($0) }, adjusted: { value, _ in value }, update: { next in
                        guard noteEditsAvailable, current == selectedVelocityEdit else { return }
                        applyVelocity(next, to: current)
                    }, reportError: reportError)
                    .monospacedDigit()
                    .frame(width: 34)
                    .background(.primary.opacity(0.08), in: .rect(cornerRadius: 4))
                    .disabled(trackingVelocity)
                    .id(selection)
            }
        }
        .disabled(!noteEditsAvailable)
        .onChange(of: current) { _, _ in velocityAdjustment = nil }
    }

    private func applyVelocity(_ value: Int, to adjustment: TimelineClipPlacement.MIDIVelocityEdit?) {
        guard let adjustment else { drawVelocity = value; return }
        let changes = adjustment.changes(to: value)
        if !changes.isEmpty { edit(changes) }
    }

    private func deleteNotes(_ ids: Set<NoteID>) {
        guard noteEditsAvailable, !ids.isEmpty else { return }
        focusNoteGrid()
        edit(removals(ids))
        selection.subtract(ids)
    }
}
