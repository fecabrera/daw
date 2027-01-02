import AppKit
import Foundation
import Observation
import SwiftUI
import Synchronization

@main
struct ProjectSmoke {
    private static func checkAudioEditorWindow() {
        let saved = ProjectEditorViewport(zoom: 240, scroll: 6, verticalZoom: 1, verticalScroll: nil)
        func window(span: Double? = nil, pending: ProjectEditorViewport? = nil,
                    fit: (UInt64, UInt64)? = nil, attaching: Bool = true) -> AudioEditorWindow {
            .init(width: 600, rate: 48_000, length: 480_000, span: span, zoom: 1,
                  offset: 300, previousScale: 60, pending: pending, fit: fit, attaching: attaching)
        }
        // The first window must show the requested cycle even with a saved view pending.
        for attaching in [true, false] {
            let fit = window(pending: saved, fit: (96_000, 24_000), attaching: attaching)
            precondition(abs(fit.scale - 1200) < 1e-8 && fit.offset == 2400)
            precondition(abs(fit.scale * 0.5 - 600) < 1e-8)
        }
        let restored = window(pending: saved)
        precondition(restored.scale == 240 && restored.offset == 1440)
        let resized = window(span: 240_000)
        precondition(resized.scale == 240 && resized.offset == 1200)
        let attached = window(span: 240_000, attaching: false)
        precondition(attached.scale == 240 && attached.offset == 300)
        let empty = window()
        precondition(empty.span == 480_000 && empty.scale == 120 && empty.offset == 600)
    }

    private static func checkBeatVerticalRestore() {
        var restore = BeatVerticalRestore()
        precondition(restore.update(offset: 0, limit: 80) == .wait)
        for target in [CGFloat(17), 72] {
            restore.begin(at: target)
            precondition(restore.update(offset: 0, limit: 0) == .wait)
            precondition(restore.update(offset: 0, limit: target - 1) == .wait)
            precondition(restore.update(offset: 0, limit: target) == .scrollTo(target))
            // Retiling can publish geometry at the initial origin again.
            precondition(restore.update(offset: 0, limit: target + 1) == .scrollTo(target))
            precondition(restore.update(offset: target, limit: target + 1) == .accept(target))
            precondition(restore.update(offset: 0, limit: target + 1) == .accept(0))
            restore.end()
        }
        restore.begin(at: 72)
        restore.beginUserScroll()
        precondition(restore.update(offset: 4, limit: 36) == .accept(4))
    }

    @MainActor
    private static func checkTimelineMarquee(_ demo: SoundDeskProject) {
        // Crossing a page must keep both edges of the visible Timeline in
        // the clip host. Its size is independent of the project duration.
        for offset: CGFloat in [0, 199.5, 200, 399.5, 400, 12_345_678] {
            let window = TimelineClipWindow(offset: offset, viewport: 199.5)
            precondition(window.start <= offset && offset + 199.5 <= window.start + window.width)
            precondition(window.width == 600)
            precondition(window == TimelineClipWindow(offset: floor(offset / 200) * 200, viewport: 199.5))
        }
        let rows = demo.visibleRows(collapsed: [])
        let first = rows[0].clips[0].id, second = rows[1].clips[0].id
        let layout = TimelineMarqueeDrag.Layout(rows: rows, scale: 10, sampleRate: demo.sampleRateHz,
                                               rowHeight: 40, viewport: CGSize(width: 200, height: 80))
        let origin = CGPoint(x: 180, y: 10)
        let gesture = TimelineClipMarquee(origin: origin, previous: .init(ids: [], primary: nil), toggles: false)
        let highlights = TimelineClipHighlights()
        let unaffected = Mutex(false)
        withObservationTracking {
            precondition(!highlights[rows[2].clips[0].id])
        } onChange: {
            unaffected.withLock { $0 = true }
        }
        let drag = TimelineMarqueeDrag(layout: layout, marquee: gesture, highlights: highlights)
        func move(_ x: CGFloat, _ y: CGFloat, offset: CGPoint = .zero) -> TimelineClipMarquee.Selection? {
            drag.update(to: CGPoint(x: x, y: y), offset: offset) { _ in
                preconditionFailure("Plain selection must not search the project for a primary clip")
            }
        }
        // Track the same read as a clip button. A different clip crossing must not wake it.
        let firstInvalidated = Mutex(false)
        withObservationTracking {
            precondition(!highlights[first])
        } onChange: {
            firstInvalidated.withLock { $0 = true }
        }
        precondition(move(160, 25) == nil)
        precondition(!firstInvalidated.withLock { $0 })
        precondition(drag.rectangle == CGRect(x: 160, y: 10, width: 20, height: 15))
        precondition(move(110, 10) == .init(ids: [first], primary: first))
        precondition(firstInvalidated.withLock { $0 } && highlights[first])
        let focusChanged = Mutex(false)
        withObservationTracking {
            precondition(drag.primary == first)
        } onChange: {
            focusChanged.withLock { $0 = true }
        }
        let firstRedrawn = Mutex(false)
        withObservationTracking {
            precondition(highlights[first])
        } onChange: {
            firstRedrawn.withLock { $0 = true }
        }
        precondition(move(100, 50) == .init(ids: [first, second], primary: first))
        precondition(highlights[second])
        precondition(move(100, 30) == .init(ids: [first], primary: first))
        precondition(!highlights[second])
        precondition(move(100, 50) == .init(ids: [first, second], primary: first))
        precondition(drag.highlights === highlights && highlights[second])
        precondition(!firstRedrawn.withLock { $0 })
        precondition(!focusChanged.withLock { $0 })
        precondition(move(90, 60) == nil)
        precondition(drag.rectangle == CGRect(x: 90, y: 10, width: 90, height: 50))
        precondition(move(90, 60, offset: CGPoint(x: 0, y: 45)) == .init(ids: [second], primary: second))
        precondition(focusChanged.withLock { $0 } && drag.primary == second)
        precondition(move(90, 60) == .init(ids: [first, second], primary: second))
        precondition(move(160, 60) == .init(ids: [], primary: nil))
        precondition(drag.primary == nil && drag.selection.ids.isEmpty)
        precondition(move(100, 30) == .init(ids: [first], primary: first))
        precondition(highlights[first] && !highlights[second])
        precondition(move(100, 30, offset: CGPoint(x: 125, y: 0)) == .init(ids: [], primary: nil))
        precondition(!highlights[first])
        let edge = layout.bounds(rows[0].clips[0], row: 0).maxX
        precondition(move(edge, 30) == nil && !highlights[first])
        precondition(move(edge - 1, 30) == .init(ids: [first], primary: first))
        drag.layout = .init(rows: rows, scale: 5, sampleRate: demo.sampleRateHz,
                            rowHeight: 40, viewport: layout.viewport)
        precondition(move(100, 30) == .init(ids: [], primary: nil))

        let both = TimelineClipMarquee.Selection(ids: [first, second], primary: nil)
        let membershipChanged = Mutex(false)
        let primaryOnly = TimelineMarqueeDrag(layout: layout, marquee: .init(origin: origin, previous: both, toggles: false),
                                              highlights: highlights)
        withObservationTracking {
            precondition(highlights[first] && highlights[second])
        } onChange: {
            membershipChanged.withLock { $0 = true }
        }
        precondition(primaryOnly.update(to: CGPoint(x: 100, y: 50), offset: .zero) { _ in nil }
                     == .init(ids: both.ids, primary: first))
        precondition(!membershipChanged.withLock { $0 }, "Changing only the primary clip must not redraw a highlight")

        let hidden = rows[3].clips[0].id
        let previous = TimelineClipMarquee.Selection(ids: [first, hidden], primary: first)
        let shift = TimelineMarqueeDrag(layout: layout, marquee: .init(origin: origin, previous: previous, toggles: true),
                                        highlights: highlights)
        // The next drag drops the second clip from the initial set.
        precondition(membershipChanged.withLock { $0 })
        func toggle(_ x: CGFloat) -> TimelineClipMarquee.Selection? {
            shift.update(to: CGPoint(x: x, y: 30), offset: .zero) { ids in
                precondition(ids == [hidden])
                return hidden
            }
        }
        precondition(toggle(100) == .init(ids: [hidden], primary: hidden))
        precondition(!highlights[first] && highlights[hidden])
        precondition(toggle(90) == nil)
        precondition(toggle(160) == previous)
        precondition(highlights[first] && highlights[hidden])
        precondition(toggle(100) == .init(ids: [hidden], primary: hidden))
        // Escape restores the previous set. Committing it again is a no-op.
        highlights.display(previous.ids)
        precondition(highlights[first] && highlights[hidden])
        withObservationTracking {
            precondition(highlights[first])
        } onChange: {
            preconditionFailure("Committing the visible selection must not redraw it")
        }
        highlights.display(previous.ids)
        precondition(!unaffected.withLock { $0 })
    }

    static func main() async throws {
        checkBeatVerticalRestore()
        checkAudioEditorWindow()
        if CommandLine.arguments.dropFirst().first == "--workflow-screenshots" {
            try captureWorkflowScreenshots(
                at: URL(filePath: CommandLine.arguments[2], directoryHint: .isDirectory),
                themes: URL(filePath: CommandLine.arguments[3], directoryHint: .isDirectory))
            return
        }
        let defaults = SoundDeskDefaults.shared
        precondition(SoundDeskAccent.standard == .lime)
        precondition(defaults.pageFrameWidthRange.contains(defaults.pageFrameWidth))
        precondition(defaults.pageFrameCornerRange.contains(defaults.pageFrameCorners))
        precondition(defaults.clipChannels.left && defaults.clipChannels.right)
        try checkEffectMonitoringRequests()
        if CommandLine.arguments.dropFirst().first == "--effect-monitor" {
            print("Timeline effect monitoring checks passed.")
            return
        }
        try checkEffectMonitor()
        checkDynamicsPlotOutput()
        await checkLiveEffectResponse()
        checkPlotDrags()
        checkPlotBandDeletion()
        checkEditCommands()
        checkMIDIVelocityEdit()
        checkMIDINoteDraw()
        checkMIDINoteSnapping()
        checkClipSnapPriority()
        checkLoopBandPointer()
        checkEditorPlayheadDrag()
        checkTrackRenameOwnership()
        checkMIDINoteCursors()
        checkPageFramePadding()
        checkPianoKeys()
        checkBeatValueEditing()
        checkBeatScrollWindow()
        checkBeatStepHandoff()
        checkLowerPaneFocus()
        checkControlDetents()
        checkKnobFineDrag()
        checkCatalogFrequencyKnobs()
        checkCatalogDriveKnobs()
        checkCatalogQKnobs()
        checkTimingReadoutMotion()
        checkTempoDragMotion()
        let returns = ReturnBankLayout(rowCount: 5, rowHeight: 50, workspaceHeight: 600, headerHeight: 40,
                                               masterHeight: 43, preferredHeight: 180)
        precondition(returns.height == 180 && returns.top == 377)
        precondition(returns.row(at: 376, scrollOffset: 70) == nil)
        precondition(returns.row(at: 378, scrollOffset: 0) == 0)
        precondition(returns.row(at: 378, scrollOffset: 70) == 1)
        precondition(returns.row(at: 556, scrollOffset: 70) == 4)
        precondition(returns.row(at: 557, scrollOffset: 70) == nil)
        precondition(trackHeaderRevealOffset(row: 2, rowHeight: 50, offset: 70, viewportHeight: 180) == nil)
        precondition(trackHeaderRevealOffset(row: 1, rowHeight: 50, offset: 70, viewportHeight: 180) == 50)
        precondition(trackHeaderRevealOffset(row: 4, rowHeight: 50, offset: 10, viewportHeight: 180) == 70)
        precondition(trackHeaderRevealOffset(row: 2, rowHeight: 50, offset: 100, viewportHeight: 20) == nil)
        let emptyReturns = ReturnBankLayout(rowCount: 0, rowHeight: 50, workspaceHeight: 600, headerHeight: 40,
                                                    masterHeight: 0, preferredHeight: 180)
        precondition(emptyReturns.height == 0 && emptyReturns.top == 600)
        let clock = ProjectClock(rate: 48_000, bpm: 120, signature: .commonTime, timing: nil)
        let clipEdge = TimelineClipSnapGeometry(clock: clock, scale: 96, sampleRate: 48_000)
        let snappedEdge = clipEdge.edgeDelta(-1, from: 1_000, snap: true)
        let freeEdge = clipEdge.edgeDelta(-1, from: 1_000, snap: false)
        let stationaryEdge = clipEdge.edgeDelta(0, from: 1_000, snap: true)
        precondition(snappedEdge.frames == -1_000 && snappedEdge.target == 0)
        precondition(freeEdge.frames == -500 && freeEdge.target == nil)
        precondition(stationaryEdge.frames == 0 && stationaryEdge.target == nil)
        precondition(NSImage(systemSymbolName: "waveform", accessibilityDescription: nil) != nil &&
                     NSImage(systemSymbolName: "gearshape.fill", accessibilityDescription: nil) != nil)
        let firstClip = UUID(), secondClip = UUID(), otherTrackClip = UUID()
        let previous = TimelineClipMarquee.Selection(ids: [firstClip, otherTrackClip], primary: firstClip)
        let marquee = TimelineClipMarquee(origin: CGPoint(x: 120, y: 40), previous: previous, toggles: true)
        let bounds = marquee.rectangle(to: CGPoint(x: 75, y: 5), in: CGRect(x: 100, y: 0, width: 80, height: 50))
        precondition(bounds == CGRect(x: 100, y: 5, width: 20, height: 35))
        precondition(marquee.selection(hitting: [firstClip, secondClip]) ==
                     .init(ids: [secondClip, otherTrackClip], primary: secondClip))
        let replacement = TimelineClipMarquee(origin: .zero, previous: previous, toggles: false)
        precondition(replacement.selection(hitting: [secondClip]) == .init(ids: [secondClip], primary: secondClip))
        precondition(WorkspaceZoom.wheelAction(dx: 20, dy: 1, precise: true, shift: false, command: false) == nil)
        precondition(WorkspaceZoom.wheelAction(dx: 0, dy: 10, precise: true, shift: false, command: false) == nil)
        precondition(WorkspaceZoom.wheelAction(dx: 0, dy: -1, precise: false, shift: false, command: false) == .panTracks(36))
        precondition(WorkspaceZoom.wheelAction(dx: 0, dy: 1, precise: false, shift: true, command: false) == .panTime(-36))
        precondition(WorkspaceZoom.wheelAction(dx: -10, dy: 0, precise: true, shift: true, command: false) == .panTime(10))
        precondition(WorkspaceZoom.wheelAction(dx: 0, dy: 1, precise: false, shift: false, command: true) == .time(exp2(0.15)))
        precondition(WorkspaceZoom.wheelAction(dx: 0, dy: -1, precise: false, shift: true, command: true) == .tracks(exp2(-0.15)))
        precondition(WorkspaceZoom.wheelAction(dx: 0, dy: 0, precise: false, shift: true, command: true) == nil)
        precondition(WorkspaceZoom.wheelAction(dx: -20, dy: 1, precise: true, shift: false,
                                                command: false, overPinnedLanes: true) == .panTime(20))
        precondition(WorkspaceZoom.wheelAction(dx: 1, dy: -12, precise: true, shift: false,
                                                command: false, overPinnedLanes: true) == .panTracks(12))
        precondition(WorkspaceZoom.wheelAction(dx: 0, dy: 1, precise: false, shift: false,
                                                command: true, overPinnedLanes: true) == .time(exp2(0.15)))
        precondition(WorkspaceZoom.pinchAction(magnification: 0.25, shift: false) == .time(1.25))
        precondition(WorkspaceZoom.pinchAction(magnification: -0.25, shift: false) == .time(0.75))
        precondition(WorkspaceZoom.pinchAction(magnification: 0.25, shift: true) == .tracks(1.25))
        precondition(WorkspaceZoom.pinchAction(magnification: -0.25, shift: true) == .tracks(0.75))
        precondition(WorkspaceZoom.pinchAction(magnification: 0, shift: false) == nil)
        precondition(WorkspaceZoom.pinchAction(magnification: -1, shift: true) == nil)
        precondition(WorkspaceZoom.trackHeightAtPointer(1.85) == 2)
        precondition(WorkspaceZoom.trackHeightAtPointer(2.15) == 2)
        precondition(WorkspaceZoom.trackHeightAtPointer(1.84) == 1.84)
        precondition(WorkspaceZoom.trackHeightAtPointer(2.16) == 2.16)
        precondition(WorkspaceZoom.trackHeightRange == 0...4)
        precondition([0.0, 0.5, 1, 2, 3, 4].map(WorkspaceZoom.trackRowHeight(at:)) == [22, 32, 42, 70, 98, 126])
        precondition(WorkspaceZoom.trackHeightAtPointer(0.85) == 1)
        precondition(WorkspaceZoom.trackHeightAtPointer(1.15) == 1)
        precondition(WorkspaceZoom.trackHeightAtPointer(0.84) == 0.84)
        precondition(WorkspaceZoom.trackHeightAtPointer(1.16) == 1.16)
        precondition(WorkspaceZoom.zoomTrackHeight(0, by: 2) > 0)
        precondition(WorkspaceZoom.zoomTrackHeight(1, by: 0.25) == 0)
        precondition(WorkspaceZoom.zoomTrackHeight(2, by: 1.5) == 3)
        precondition(WorkspaceZoom.trackHeightAtPointer(3.85) == 4)
        var snap = TimelineSnapFeedback<Int>()
        precondition(snap.reached(1))
        precondition(!snap.reached(1))
        precondition(snap.reached(2))
        precondition(!snap.reached(nil))
        precondition(snap.reached(2))
        snap.reset(to: 3)
        precondition(!snap.reached(3))
        snap.reset()
        precondition(snap.reached(3))
        let bandLayout = EffectStripDragLayout(widths: [86, 86, 86, 86], gap: 4)
        precondition(bandLayout.target(source: 1, translation: 44) == 1)
        precondition(bandLayout.target(source: 1, translation: 45) == 2)
        precondition(bandLayout.target(source: 1, translation: -45) == 0)
        let drag = EffectStripDragPreview(source: 1, target: 3, translation: 160)
        precondition((0..<4).map { drag.offset(for: $0, layout: bandLayout) } == [0, 160, -90, -90])
        let cancelled = EffectStripDragPreview(source: 1, target: nil, translation: 160)
        precondition(cancelled.offset(for: 3, layout: bandLayout) == 0)
        let layerIDs = (0..<5).map { _ in UUID() }
        let layers = EffectStripDragScope(pressed: 3, ids: layerIDs, selection: [layerIDs[1], layerIDs[3]],
                                                  stripWidth: 86, gap: 4)
        precondition(layers.movingRows == [1, 3] && layers.remainingRows == [0, 2, 4])
        precondition(layers.layout.widths == [86, 86, 176, 86] && layers.source == 2)
        precondition(layers.offset(forMovingRow: 3, translation: 20) == 20)
        precondition(layers.offset(forMovingRow: 1, translation: 20) == 110)
        precondition(layers.offset(forStationaryRow: 2, target: 3) == -90)
        precondition(layers.offset(forStationaryRow: 4, target: nil) == 0)
        precondition(layers.changesOrder(at: layers.source))
        let unselected = EffectStripDragScope(pressed: 2, ids: layerIDs, selection: [layerIDs[1], layerIDs[3]],
                                                      stripWidth: 86, gap: 4)
        precondition(unselected.movingRows == [2] && !unselected.changesOrder(at: unselected.source))
        let tabs = EffectStripDragScope(pressed: 0, ids: layerIDs, selection: [layerIDs[0], layerIDs[2]],
                                                stripWidth: 34, gap: 1)
        let end = tabs.remainingRows.count
        precondition(tabs.layout.target(source: tabs.source, translation: 3 * 35) == end)
        let snapped = tabs.layout.snappedOffset(from: tabs.source, to: end)
        precondition(tabs.offset(forMovingRow: 0, translation: snapped) == 105)
        precondition(tabs.offset(forMovingRow: 2, translation: snapped) == 70)
        precondition(tabs.offset(forStationaryRow: 4, target: end) == -70)
        let mirroredStrips = tabs.snappedPreview(at: end, stripWidth: 86, gap: 4)
        precondition(!mirroredStrips.held && mirroredStrips.target == end)
        precondition(mirroredStrips.scope?.offset(forMovingRow: 0, translation: mirroredStrips.translation) == 270)
        precondition(mirroredStrips.scope?.offset(forMovingRow: 2, translation: mirroredStrips.translation) == 180)
        precondition(mirroredStrips.scope?.offset(forStationaryRow: 4, target: end) == -180)
        let mirroredTabs = layers.snappedPreview(at: 0, stripWidth: 34, gap: 1)
        precondition(!mirroredTabs.held && mirroredTabs.target == 0 && mirroredTabs.translation == -70)
        precondition(mirroredTabs.scope?.offset(forMovingRow: 1, translation: mirroredTabs.translation) == -35)
        precondition(mirroredTabs.scope?.offset(forStationaryRow: 2, target: 0) == 35)
        let connectionLayout = EffectStripDragLayout(widths: [118, 566, 118], gap: 4)
        precondition(connectionLayout.target(source: 1, translation: -61) == 0)
        precondition(connectionLayout.target(source: 1, translation: 61) == 2)
        let movedConnection = EffectStripDragPreview(source: 1, target: 2,
            translation: connectionLayout.snappedOffset(from: 1, to: 2), held: false)
        precondition((0..<3).map { movedConnection.offset(for: $0, layout: connectionLayout) } == [0, 122, -570])
        let effectLayout = EffectStripDragLayout(widths: [248, 42, 580], gap: 0)
        let effectIDs = Array(layerIDs.prefix(3))
        let effectGroup = EffectStripDragScope(pressed: 2, ids: effectIDs, selection: [effectIDs[2], effectIDs[0]],
                                                       layout: effectLayout)
        precondition(effectGroup.movingRows == [0, 2] && effectGroup.remainingRows == [1] && effectGroup.layout.widths == [42, 828])
        precondition(effectGroup.offsetInMovingGroup(of: 2) == 248 && effectGroup.offset(forMovingRow: 2, translation: 0) == 0)
        let groupSnap = effectGroup.layout.snappedOffset(from: effectGroup.source, to: 0)
        precondition(effectGroup.changesOrder(at: 0) && effectGroup.offset(forMovingRow: 2, translation: groupSnap) == -42)
        precondition(effectGroup.offset(forStationaryRow: 1, target: 0) == 580)
        let allEffects = EffectStripDragScope(pressed: 1, ids: effectIDs, selection: Set(effectIDs), layout: effectLayout)
        precondition(allEffects.offsetInMovingGroup(of: 1) == 248 && !allEffects.changesOrder(at: 0))
        let catalogOrder = ["Drive", "Bitcrusher", "Saturator"]
        precondition(CatalogLibrary.dragSelection(from: "Saturator", selected: ["Bitcrusher"], visible: catalogOrder) == ["Saturator"])
        precondition(CatalogLibrary.dragSelection(from: "Saturator", selected: ["Saturator", "Drive"], visible: catalogOrder) == ["Drive", "Saturator"])
        precondition(CatalogLibrary.dragSelection(from: "Limiter", selected: ["Bitcrusher"], visible: catalogOrder).isEmpty)
        let layoutWithGhost = EffectStripDragLayout(widths: [248, 100, 42, 580], gap: 0)
        for leading in [-10, 123, 125, 268, 270, 579, 581, 1_000] as [CGFloat] {
            precondition(effectLayout.insertionIndex(at: leading)
                == layoutWithGhost.target(source: 1, translation: leading - 248))
        }
        precondition(effectLayout.insertionIndex(at: 124) == 1 && effectLayout.insertionIndex(at: 269) == 2)
        precondition((0...3).map(effectLayout.insertionOffset(at:)) == [0, 248, 290, 870])
        let emptyChain = EffectStripDragLayout(widths: [], gap: 0)
        precondition(emptyChain.insertionIndex(at: 50) == 0 && emptyChain.insertionOffset(at: 0) == 0)
        let titleRail = CGRect(x: 0, y: 24, width: 26, height: 194)
        precondition(effectLayout.strip(at: CGPoint(x: 258, y: 40), handle: titleRail) == 1)
        precondition(effectLayout.strip(at: CGPoint(x: 258, y: 12), handle: titleRail) == nil)
        precondition(effectLayout.strip(at: CGPoint(x: 278, y: 40), handle: titleRail) == nil)
        precondition(effectLayout.strip(at: CGPoint(x: 340, y: 40), handle: titleRail) == nil)
        precondition(effectLayout.target(source: 1, translation: 289) == 1)
        precondition(effectLayout.target(source: 1, translation: 290) == 2)
        let movedEffect = EffectStripDragPreview(source: 1, target: 2,
            translation: effectLayout.snappedOffset(from: 1, to: 2), held: false)
        precondition((0..<3).map { movedEffect.offset(for: $0, layout: effectLayout) } == [0, 580, -42])
        precondition(WorkspaceZoom.offset(
            from: 200, at: 100, oldScale: 100, newScale: 200, duration: 12, viewport: 500
        ) == 500)
        precondition(WorkspaceZoom.offset(
            from: 200, at: 100, oldScale: 100, newScale: 20, duration: 12, viewport: 500
        ) == 0)
        checkPlayheadFollow()
        checkEffectKnobReadouts()
        let url = URL(filePath: CommandLine.arguments[1])
        let demo = try await SoundDeskProject.load(url)
        precondition(demo.projectId == UUID(uuidString: "c385f2b7-f340-5cd0-9c7f-e732eb051ed7"))
        precondition(demo.tracks.count == 4 && demo.lastFrame == 576_000)
        checkTimelineMarquee(demo)
        checkTrackMovePreview(demo)
        precondition(demo.transport.playheadFrame == 288_256)
        precondition(demo.transport.loop?.enabled == false && demo.transport.loop?.endFrame == 576_000)
        precondition(demo.seconds(demo.lastFrame) == 12 && demo.clock.initialBeatSeconds == 0.5)
        let demoPosition = demo.clock.position(at: demo.transport.playheadFrame)
        precondition(demoPosition.bar == 4 && demoPosition.beat == 1)
        precondition(demo.visibleRows(collapsed: [])[0].mix.pan == -0.1)
        precondition(demo.clock.boundedFrame(13_000, within: 0...60_000, scale: 70, snap: true) == 12_000)
        precondition(demo.clock.boundedFrame(13_000, within: 0...60_000, scale: 70, snap: false) == 13_000)
        precondition(demo.clock.boundedFrame(61_000, within: 0...60_001, scale: 70, snap: true) == 60_001)
        precondition(demo.clock.nearestGridFrame(to: 13_000, within: 0...60_000, scale: 20) == 24_000)
        precondition(demo.clock.nearestGridFrame(to: 13_000, within: 12_001...23_999, scale: 70) == nil)
        precondition(demo.clock.nearestGridFrame(to: 13_000, within: 12_001...60_000, scale: 70) == 24_000)

        let reopened = try await SoundDeskProject.load(url)
        precondition(reopened.tracks.map(\.id) == demo.tracks.map(\.id))

        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: folder) }
        let fixture = folder.appending(path: "project.json")
        let data = try Data(contentsOf: url)
        var manifest = try JSONSerialization.jsonObject(with: data) as! [String: Any]
        manifest["timing"] = [
            "tempos": [["start_frame": 0, "bpm": 120], ["start_frame": 48_000, "bpm": 60]],
            "signatures": [
                ["start_frame": 0, "signature": ["numerator": 4, "denominator": 4]],
                ["start_frame": 192_000, "signature": ["numerator": 7, "denominator": 8]]
            ]
        ]
        try JSONSerialization.data(withJSONObject: manifest).write(to: fixture)
        let mapped = try await SoundDeskProject.load(fixture)
        precondition(mapped.clock.nearestGridFrame(to: 143_800, within: 0...240_000, scale: 70) == 144_000)
        precondition(mapped.clock.nearestGridFrame(to: 191_800, within: 0...240_000, scale: 70) == 192_000)
        precondition(mapped.clock.snappedGridFrame(191_800, within: 0...240_000, scale: 70, bypass: false).frame == 192_000)
        precondition(mapped.clock.timing(at: 47_999).bpm == 120)
        precondition(mapped.clock.timing(at: 48_000).bpm == 60)
        precondition(mapped.clock.shifted(36_000, by: 1, bars: false) == 72_000)
        precondition(mapped.clock.shifted(36_000, by: -2, bars: false) == 0)
        precondition(mapped.clock.timingAnchor(at: 60_000, isTempo: true) == 48_000)
        precondition(mapped.clock.timing(at: 191_999).signature.numerator == 4)
        let changedMeter = mapped.clock.timing(at: 192_000).signature
        precondition(changedMeter.numerator == 7 && changedMeter.denominator == 8)
        let ramp = try JSONDecoder().decode(SoundDeskProject.Timing.self, from: Data("""
            {"version":2,"tempos":[{"startFrame":0,"bpm":120},{"startFrame":48000,"bpm":60},
              {"startFrame":48000,"bpm":100},{"startFrame":72000,"bpm":140}]}
            """.utf8))
        let rampClock = ProjectClock(timing: ramp)
        precondition(rampClock.timing(at: 24_000).bpm == 90)
        precondition(rampClock.timing(at: 48_000).bpm == 100)
        precondition(rampClock.timing(at: 60_000).bpm == 120)
        precondition(rampClock.quarter(at: 48_000) == 1.5)
        precondition(abs(rampClock.frame(at: rampClock.quarter(at: 24_000)) - 24_000) < 1e-8)
        precondition(abs(rampClock.frame(at: rampClock.quarter(at: 60_000)) - 60_000) < 1e-8)
        typealias BeatResolution = SoundDeskProject.Asset.BeatPattern.Resolution
        precondition(BeatResolution.allCases.map { $0.label(in: .commonTime) } == ["1/4", "1/8", "1/16", "1/32"])
        precondition(BeatResolution.allCases.map { $0.label(in: changedMeter) } == ["2/7", "1/7", "1/14", "1/28"])
        precondition(!changedMeter.hasBeatBoundary(at: 240) && changedMeter.hasBeatBoundary(at: 480))
        precondition(!SoundDeskProject.Signature.commonTime.hasBeatBoundary(at: 480))
        let duration = ClipDuration(frames: 85_000, sampleRate: 48_000, bpm: 120, signature: changedMeter)
        precondition(duration.text(bars: true) == "0001" && duration.text(bars: false) == "00")
        precondition(duration.shifted(by: 1, bars: true, within: 1...200_000).frames == 169_000)
        precondition(duration.shifted(by: 1, bars: false, within: 1...200_000).frames == 97_000)
        precondition(duration.shifted(by: -8, bars: true, within: 1...200_000).frames == 1)
        precondition(duration.shifted(by: 1, bars: true, within: 1...90_000).frames == 90_000)
        precondition(duration.shifted(by: 0.1, bars: false, within: 1...200_000) == duration)
        let fractional = ClipDuration(frames: 16_552, sampleRate: 48_000, bpm: 174, signature: .commonTime)
        precondition(fractional.text(bars: false) == "01")
        precondition(fractional.shifted(by: 1, bars: false, within: 1...200_000).frames == 33_104)
        let meterStart = mapped.clock.position(at: 192_000)
        precondition(meterStart.bar == 3 && meterStart.beat == 1)
        let followingBeat = mapped.clock.position(at: 216_000)
        precondition(followingBeat.bar == 3 && followingBeat.beat == 2)
        precondition(mapped.clock.frame(from: 0, referenceOffset: 72_000) == 96_000)
        precondition(demo.clock.ticks(scale: 70, offset: 0, width: 140).first { $0.x > 0 }?.x == 17.5)
        precondition(demo.clock.ticks(scale: 70, offset: 0, width: 140).compactMap(\.label) == ["1", "2"])
        precondition(demo.clock.ticks(scale: 200, offset: 0, width: 200).compactMap(\.label) == ["1.1", "1.2", "1.3"])
        let barTwo = mapped.clock.ticks(scale: 70, offset: 0, width: 350).first { $0.label == "2" }
        precondition(abs((barTwo?.x ?? 0) - 210) < 0.01)
        precondition(demo.clock.ticks(scale: 70, offset: 105, width: 70).first { $0.label == "2" }?.x == 35)

        let groupID = UUID()
        let beatID = UUID()
        let nestedID = UUID()
        let childID = UUID()
        let subtrackID = UUID()
        let group: [String: Any] = ["id": groupID.uuidString, "name": "Group", "kind": "group", "clips": []]
        let nested: [String: Any] = [
            "id": nestedID.uuidString, "name": "Nested group", "kind": "group", "clips": [],
            "group_id": groupID.uuidString
        ]
        let beat: [String: Any] = [
            "id": beatID.uuidString, "name": "Beat", "kind": "beat", "clips": [],
            "color": ["r": 255, "g": 238, "b": 88],
            "group_id": nestedID.uuidString, "group_collapsed": true,
            "beat": ["subtracks": [["id": subtrackID.uuidString, "name": "Kick", "muted": true, "soloed": false,
                                   "instrument": ["main": ["gain_db": -3, "pan": 0.2]]]]]
        ]
        let child: [String: Any] = [
            "id": childID.uuidString, "name": "MIDI", "kind": "midi", "clips": [], "group_id": groupID.uuidString
        ]
        manifest["tracks"] = [group, nested, beat, child]
        try JSONSerialization.data(withJSONObject: manifest).write(to: fixture)
        let grouped = try await SoundDeskProject.load(fixture)
        let savedCollapse = Set(grouped.tracks.filter { $0.groupCollapsed == true }.map(\.id))
        precondition(grouped.visibleRows(collapsed: savedCollapse).map(\.name) == ["Group", "Nested group", "Beat", "MIDI"])
        precondition(grouped.visibleRows(collapsed: [groupID]).map(\.name) == ["Group"])
        precondition(grouped.visibleRows(collapsed: [nestedID]).map(\.name) == ["Group", "Nested group", "MIDI"])
        let expanded = grouped.visibleRows(collapsed: [])
        precondition(expanded.map(\.depth) == [0, 1, 2, 3, 1])
        precondition(expanded[3].name == "Kick" && expanded[3].muted && expanded[3].clips.isEmpty)
        precondition(expanded[3].mix.gainDb == -3 && expanded[3].mix.pan == 0.2)
        precondition(expanded[3].color?.r == 255 && expanded[3].ancestorColors.last?.g == 238)
        var mixerTracks = grouped.tracks
        var secondSubtrack = mixerTracks[2].beat!.subtracks[0]
        secondSubtrack.id = UUID()
        mixerTracks[2].beat!.subtracks.append(secondSubtrack)
        mixerTracks.append(demo.tracks[3])
        let mixerRows = grouped.visibleRows(collapsed: [], in: mixerTracks)
        let groupOrder = MixerTrackOrder(at: 0, in: mixerRows, selected: [])!
        precondition(groupOrder.movingRows == Array(0..<6) && groupOrder.remainingRows == [6])
        let groupScope = EffectStripDragScope(order: groupOrder, stripWidth: 120)
        precondition(groupScope.layout.target(source: groupOrder.source, translation: 59) == 0)
        precondition(groupScope.layout.target(source: groupOrder.source, translation: 60) == 1)
        precondition(groupScope.offset(forStationaryRow: 6, target: 1) == -720)

        let mixedSelection = Set([1, 2, 6].map { mixerRows[$0].id })
        let batch = MixerTrackOrder(at: 6, in: mixerRows, selected: mixedSelection)!
        precondition(batch.selection == [mixerRows[1].id, mixerRows[6].id])
        precondition(batch.movingBranches == [1..<5, 6..<7])
        precondition(batch.movingRows == [1, 2, 3, 4, 6] && batch.remainingRows == [0, 5])
        let batchScope = EffectStripDragScope(order: batch, stripWidth: 120)
        precondition(batchScope.movingOrigin + 4 * 120 == 6 * 120) // The grabbed strip starts under the pointer.
        precondition(batchScope.offset(forStationaryRow: 0, target: 0) == 600)
        precondition(batchScope.offset(forStationaryRow: 5, target: 0) == 120)
        precondition(batch.changesOrder(at: batch.source))

        let subtrackOrder = MixerTrackOrder(at: 3, in: mixerRows, selected: mixedSelection)!
        precondition(subtrackOrder.movingRows == [3] && subtrackOrder.remainingRows == [4])
        precondition(subtrackOrder.firstRow == 3 && !subtrackOrder.containsMovingRow(2))

        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let midi = try decoder.decode(SoundDeskProject.Asset.MIDI.self, from: Data("""
            {"notes":[{"id":"\(UUID())","start_tick":480,"length_ticks":960,"pitch":60,"velocity":100}]}
            """.utf8))
        let midiClip = try decoder.decode(SoundDeskProject.Clip.self, from: Data("""
            {"id":"\(UUID())","asset_id":"\(UUID())","name":"MIDI","start_frame":0,"length_frames":144000,
             "source_offset_frame":24000,"stretch":{"source_frames":1,"output_frames":2},
             "repeat":{"length_frames":48000,"phase_frame":12000}}
            """.utf8))
        let midiMarks = ClipPattern(midi: midi).marks(
            clip: midiClip, clock: demo.clock, visible: 32_000..<92_000, framesPerPoint: 48_000 / 70
        )
        precondition(midiClip.firstCycleFrames == 36_000)
        let midiTime = ClipPatternTime(clip: midiClip, clock: clock)
        let editable = [600, 660, 1_420, 1_440].map { tick in
            SoundDeskProject.Asset.MIDI.Note(id: UUID(), startTick: UInt32(tick),
                                           lengthTicks: 120, pitch: 60, velocity: 100)
        }
        precondition(midiTime.editableNotes(editable).map(\.startTick) == [660, 1_420])
        checkEditorMarquee(clip: midiClip)
        let shortBeatLoop = try decoder.decode(SoundDeskProject.Clip.self, from: Data("""
            {"id":"\(UUID())","asset_id":"\(UUID())","name":"Beat","start_frame":0,"length_frames":576000,
             "source_offset_frame":0,"repeat":{"length_frames":288000,"phase_frame":0}}
            """.utf8))
        let slowClock = ProjectClock(rate: 48_000, bpm: 80, signature: .commonTime, timing: nil)
        let beatGrid = BeatEditorGrid(clip: shortBeatLoop, clock: slowClock, stepTicks: 960, count: 12)
        let beatCells = beatGrid.cells(visible: 0..<beatGrid.length, scale: 0.1)
        precondition(beatGrid.length == 4 * 3840 && beatGrid.frame(at: 2 * 3840) == 288_000)
        precondition(beatCells.count == 16 && beatCells.filter(\.ghost).count == 8)
        precondition(beatCells[8].tick == 0 && beatCells[8].span.lowerBound == 2 * 3840)
        let trimmedBeat = try decoder.decode(SoundDeskProject.Clip.self, from: Data("""
            {"id":"\(UUID())","asset_id":"\(UUID())","name":"Trimmed beat","start_frame":0,"length_frames":54000,
             "source_offset_frame":27000,"stretch":{"source_frames":1,"output_frames":2}}
            """.utf8))
        let trimmedGrid = BeatEditorGrid(clip: trimmedBeat, clock: slowClock, stepTicks: 480, count: 12)
        let trimmedCells = trimmedGrid.cells(visible: 0..<trimmedGrid.length, scale: 1)
        precondition(trimmedGrid.length == 720)
        precondition(trimmedCells.map(\.tick) == [0, 480, 960])
        precondition(trimmedCells.map(\.span) == [0..<120, 120..<600, 600..<720])
        let phasedBeat = try decoder.decode(SoundDeskProject.Clip.self, from: Data("""
            {"id":"\(UUID())","asset_id":"\(UUID())","name":"Phased beat","start_frame":0,"length_frames":126000,
             "source_offset_frame":9000,"repeat":{"length_frames":72000,"phase_frame":18000}}
            """.utf8))
        let phasedGrid = BeatEditorGrid(clip: phasedBeat, clock: slowClock, stepTicks: 240, count: 16)
        let phasedCells = phasedGrid.cells(visible: 0..<phasedGrid.length, scale: 1)
        precondition(phasedCells.prefix(6).allSatisfy(\.ghost))
        precondition(phasedCells.filter { !$0.ghost }.map(\.tick) == Array(stride(from: 240, through: 1920, by: 240)))
        let gap = MIDIGapDraw(frame: 72_000, clips: [trimmedBeat], clock: slowClock,
                                     scale: 192, bypass: true, pitch: 64, velocity: 63)
        let backwards = gap?.preview(endingAt: 0, scale: 192, bypass: true)
        precondition(backwards?.start == trimmedBeat.endFrame && backwards?.end == 72_000 &&
                     backwards?.note.startTick == 0 && backwards?.note.pitch == 64 && backwards?.note.velocity == 63)
        var nextClip = midiClip
        nextClip.startFrame = 81_000
        let boundedGap = MIDIGapDraw(frame: 72_000, clips: [trimmedBeat, nextClip], clock: slowClock,
                                            scale: 192, bypass: true, pitch: 60)
        precondition(boundedGap?.preview(endingAt: 96_000, scale: 192, bypass: true)?.end == nextClip.startFrame)
        precondition(MIDIGapDraw(frame: 81_000, clips: [nextClip], clock: slowClock,
                                        scale: 192, bypass: true, pitch: 60) == nil)
        precondition(midiMarks.map(\.startFrame) == [0, 36_000, 84_000])
        precondition(midiMarks.map(\.endFrame) == [36_000, 84_000, 132_000])
        let retimed = ClipPattern(midi: midi).marks(
            clip: midiClip, clock: mapped.clock, visible: 0..<144_000, framesPerPoint: 48_000 / 70
        )
        precondition(retimed[1].endFrame == 120_000)
        precondition(demo.clock.repeatBoundaries(for: midiClip, pattern: false,
                                                 visible: 32_000..<100_000, framesPerPoint: 48_000 / 70)
                     == [36_000, 84_000])
        precondition(mapped.clock.repeatBoundaries(for: midiClip, pattern: true,
                                                   visible: 0..<144_000, framesPerPoint: 48_000 / 70)
                     == [36_000, 120_000])
        precondition(demo.clock.repeatBoundaries(for: midiClip, pattern: true,
                                                 visible: 32_000..<100_000, framesPerPoint: 48_000).isEmpty)
        let snare = UUID()
        let beatPattern = try decoder.decode(SoundDeskProject.Asset.BeatPattern.Pattern.self, from: Data("""
            {"bars":1,"resolution":"sixteenth","steps":[
               {"start_tick":0,"subtrack_id":"\(subtrackID)","velocity":100},
               {"start_tick":120,"subtrack_id":"\(subtrackID)","velocity":100},
               {"start_tick":240,"subtrack_id":"\(snare)","velocity":100},
               {"start_tick":480,"subtrack_id":"\(UUID())","velocity":100}]}
            """.utf8))
        let beatMarks = ClipPattern(beat: beatPattern, rows: [subtrackID, snare]).marks(
            clip: demo.tracks[0].clips[0], clock: demo.clock, visible: 0..<48_000, framesPerPoint: 48_000 / 70
        )
        precondition(beatMarks.map(\.startFrame) == [0, 6_000])
        precondition(beatMarks.map(\.endFrame) == [6_000, 12_000])
        precondition(beatMarks[0].rowFraction < beatMarks[1].rowFraction)

        manifest["sample_rate_hz"] = 0
        try JSONSerialization.data(withJSONObject: manifest).write(to: fixture)
        do {
            _ = try await SoundDeskProject.load(fixture)
            preconditionFailure("Accepted a project with a zero sample rate")
        } catch CocoaError.fileReadCorruptFile {
            print("Timeline project smoke checks passed.")
        }
    }

    @MainActor
    private static func captureWorkflowScreenshots(at directory: URL, themes: URL) throws {
        let controls: [(String, String, String, Double)] = [
            ("Filter cutoff", "daw.auto-filter", "frequency_hz", 1200),
            ("Resonance", "daw.auto-filter", "q", 1.5),
            ("Drive", "daw.drive-v2", "gain", 0.45),
            ("Exciter gain", "daw.exciter", "gain", -0.5),
        ]
        let accent = Color(red: 0.72, green: 0.86, blue: 0.23)
        struct ThemeColors: Decodable { let colors: [String: String] }
        var inputs: [SoundDeskTheme: UInt32] = [:]
        for theme in SoundDeskTheme.allCases where theme != .native {
            let data = try Data(contentsOf: themes.appending(path: "\(theme.rawValue).json"))
            let colors = try JSONDecoder().decode(ThemeColors.self, from: data).colors
            guard let input = colors["input"], let rgb = UInt32(input.dropFirst(), radix: 16) else {
                throw CocoaError(.fileReadCorruptFile)
            }
            inputs[theme] = rgb
            let scheme: ColorScheme = theme.mode == .light ? .light : .dark
            try checkKnobRails(color: theme.levelRail(in: scheme), rgb: rgb, scheme: scheme, label: theme.label)
            let renderer = ImageRenderer(content: HStack(spacing: 16) {
                ForEach(controls.indices, id: \.self) { index in
                    let (name, type, field, value) = controls[index]
                    let layout = EffectLayout(type: type)
                    let knob = layout.knob(field, band: type == "daw.exciter" ? 0 : nil)!
                    let readout = layout.readout(field, spec: knob)!
                    let reset = knob.position(knob.reset)
                    VStack(spacing: 5) {
                        Text(name).font(.caption)
                        Text(readout.label(value)).monospacedDigit()
                        KnobFace(position: knob.position(value), zero: knob.center.map(knob.position) ?? 0,
                                         accent: accent, railColor: theme.levelRail(in: scheme), size: 28,
                                         referencePositions: knob.scale == .resonance ? [reset] : [],
                                         primaryReference: knob.scale == .resonance ? reset : 0.5)
                        if let (minimum, maximum) = readout.endpoints {
                            Text("\(minimum)    \(maximum)").font(.caption2).monospacedDigit()
                        }
                    }
                    .frame(width: 120, height: 108)
                    .background(theme.palette!.panel, in: .rect(cornerRadius: 6))
                }
            }
            .padding(16)
            .background(theme.palette!.background)
            .environment(\.colorScheme, scheme))
            renderer.scale = NSScreen.screens.first?.backingScaleFactor ?? 1
            guard let image = renderer.cgImage,
                  let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
                throw CocoaError(.fileWriteUnknown)
            }
            let filename = "effect-controls-\(theme.rawValue).png"
            try data.write(to: directory.appending(path: filename))
            print("SCREENSHOT \(filename)")
        }
        try checkKnobRails(color: SoundDeskTheme.native.levelRail(in: .dark), rgb: inputs[.dark]!,
                           scheme: .dark, label: "Native Dark")
        try checkKnobRails(color: SoundDeskTheme.native.levelRail(in: .light), rgb: inputs[.light]!,
                           scheme: .light, label: "Native Light")
        let custom = SoundDeskTheme.Palette(colors: ["input": 0x456789])
        try checkKnobRails(color: custom.color("input")!, rgb: 0x456789, scheme: .dark, label: "Custom")
        print("Timeline knob rail palette checks passed.")
    }

    @MainActor
    private static func checkKnobRails(color: Color, rgb: UInt32, scheme: ColorScheme, label: String) throws {
        let expected = [Int((rgb >> 16) & 0xff), Int((rgb >> 8) & 0xff), Int(rgb & 0xff)]
        let regular = KnobFace.regularSize
        let variants: [(CGFloat, Double?)] = [(regular, nil), (KnobFace.compactSize, nil), (regular, 90)]
        for (size, angle) in variants {
            let renderer = ImageRenderer(content: KnobFace(position: 0, zero: 0, accent: .red,
                                                                    railColor: color, size: size, choiceAngle: angle)
                .environment(\.colorScheme, scheme))
            renderer.scale = 4
            // Sample the middle of the rail's left edge away from the pointer and reference marks.
            let x = Int(2.5 * size / regular * renderer.scale)
            let y = Int(size / 2 * renderer.scale)
            guard let image = renderer.cgImage,
                  let sample = image.cropping(to: CGRect(x: x, y: y, width: 1, height: 1)),
                  let srgb = CGColorSpace(name: CGColorSpace.sRGB),
                  let context = CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8,
                                          bytesPerRow: 4, space: srgb,
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue),
                  let bytes = context.data?.assumingMemoryBound(to: UInt8.self) else {
                throw CocoaError(.fileReadCorruptFile)
            }
            context.draw(sample, in: CGRect(x: 0, y: 0, width: 1, height: 1))
            let actual = [Int(bytes[0]), Int(bytes[1]), Int(bytes[2])]
            precondition(bytes[3] == 255 && zip(actual, expected).allSatisfy { abs($0 - $1) <= 1 },
                         "\(label) knob rail expected \(expected), got \(actual)")
        }
    }

    private static func checkTrackRenameOwnership() {
        let row = SoundDeskProject.Row.ID(track: UUID(), subtrack: UUID())
        let timeline = TrackNameEdit(row: row, original: "Kick", location: .trackHeader)
        let beat = TrackNameEdit(row: row, original: "Kick", location: .beatEditor)
        precondition(timeline.matches(row, in: .trackHeader) && !timeline.matches(row, in: .beatEditor))
        precondition(beat.matches(row, in: .beatEditor) && !beat.matches(row, in: .trackHeader))
        precondition(timeline.id != beat.id && !beat.matches(.init(track: row.track), in: .beatEditor))
    }

    private static func checkEditorPlayheadDrag() {
        var drag = EditorRuler.PlayheadDrag()
        precondition(drag.preview == nil)
        drag.update(24_000)
        precondition(drag.preview == 24_000)
        drag.update(48_000)
        precondition(drag.preview == 48_000)
        precondition(drag.finish(at: 72_000) == 72_000 && drag.preview == nil)
        drag.update(96_000)
        precondition(drag.cancel() && drag.preview == nil)
        drag.update(90_000)
        precondition(drag.preview == nil && drag.finish(at: 90_000) == nil)
    }

    private static func checkMIDIVelocityEdit() {
        let cell = CGRect(x: 20, y: 4, width: 20, height: 50)
        precondition(VelocityTile.velocity(at: cell.minY, in: cell) == 127)
        precondition(VelocityTile.velocity(at: cell.midY, in: cell) == 64)
        precondition(VelocityTile.velocity(at: cell.maxY, in: cell) == 1)
        let start = CGPoint(x: 0, y: 4)
        let end = CGPoint(x: 80, y: 54)
        precondition(VelocityTile.exitY(from: start, to: end, in: cell) == cell.midY)
        precondition(VelocityTile.exitY(from: start, to: CGPoint(x: 0, y: 54), in: cell) == nil)
        let first = SoundDeskProject.Asset.MIDI.Note(id: UUID(), startTick: 240, lengthTicks: 120,
                                                   pitch: 61, velocity: 30)
        let second = SoundDeskProject.Asset.MIDI.Note(id: UUID(), startTick: 720, lengthTicks: 240,
                                                    pitch: 67, velocity: 110)
        let clips = [UUID(), UUID()]
        guard let adjustment = TimelineClipPlacement.MIDIVelocityEdit([
            .init(clip: clips[0], notes: [first]), .init(clip: clips[1], notes: [second])
        ]) else { preconditionFailure("Missing MIDI velocity selection") }
        precondition(adjustment.reference == 30 && adjustment.range == 1...47)
        precondition(adjustment.changes(to: 30).isEmpty)
        let increased = adjustment.changes(to: 127)
        precondition(increased.map(\.clip) == clips && increased.allSatisfy { $0.remove.isEmpty })
        precondition(increased[0].notes == [.init(id: first.id, startTick: 240, lengthTicks: 120,
                                                  pitch: 61, velocity: 47)])
        precondition(increased[1].notes == [.init(id: second.id, startTick: 720, lengthTicks: 240,
                                                  pitch: 67, velocity: 127)])
        precondition(adjustment.changes(to: 1).flatMap(\.notes).map(\.velocity) == [1, 81])
    }

    private static func checkMIDINoteDraw() {
        guard let draw = MIDINoteDraw(bounds: 40..<130, anchorTick: 100, subdivision: 60,
                                             pitch: 61, velocity: 82) else {
            preconditionFailure("The editable clip contains a valid draw position")
        }
        let press = draw.note(endingAt: nil)
        let right = draw.note(endingAt: 200)
        let left = draw.note(endingAt: 1)
        precondition(press.startTick == 100 && press.lengthTicks == 30)
        precondition(right == press)
        precondition(left.id == press.id && left.pitch == 61 && left.velocity == 82)
        precondition(left.startTick == 40 && left.lengthTicks == 60)
        precondition(draw.note(endingAt: 100).lengthTicks == 1)
        precondition(MIDINoteDraw(bounds: 20..<20, anchorTick: 20, subdivision: 60,
                                         pitch: 61, velocity: 82) == nil)
    }

    private static func checkMIDINoteSnapping() {
        let clock = ProjectClock()
        let bounds: ClosedRange<Double> = 0...120_000
        let scale = 160.0
        // Subdivisions are ten points apart here. A bar or beat wins even when farther away.
        precondition(clock.snappedGridFrame(94_350, within: bounds, scale: scale, bypass: false).frame == 96_000)
        precondition(clock.snappedGridFrame(22_350, within: bounds, scale: scale, bypass: false).frame == 24_000)
        precondition(clock.snappedGridFrame(30_400, within: bounds, scale: scale, bypass: false).frame == 30_000)
        precondition(clock.snappedGridFrame(31_500, within: bounds, scale: scale, bypass: false).frame == 30_000)
        precondition(clock.snappedGridFrame(94_200, within: bounds, scale: scale, bypass: false).frame == 96_000)
        precondition(clock.snappedGridFrame(94_199, within: bounds, scale: scale, bypass: false).frame == 93_000)
        precondition(clock.snappedGridFrame(25_500, within: bounds, scale: 224, bypass: false).frame == 25_500)
        precondition(clock.snappedGridFrame(94_350, within: bounds, scale: scale, bypass: true).frame == 94_350)
        precondition(clock.snappedGridFrame(94_100, within: 94_200...120_000, scale: scale, bypass: false).frame == 94_200)
        precondition(clock.snappedGridFrame(94_200, within: 94_200...120_000, scale: scale, bypass: false).frame == 96_000)
        precondition(clock.snappedGridFrame(94_350, within: 93_000...95_999, scale: scale, bypass: false).frame == 93_000)

        let clip = SoundDeskProject.Clip(id: UUID(), assetId: UUID(), name: "Stretched repeat", startFrame: 3_000,
            lengthFrames: 200_000, sourceOffsetFrame: 12_000, stretch: .init(sourceFrames: 60_000, outputFrames: 120_000),
            repeat: .init(lengthFrames: 120_000, phaseFrame: 6_000), color: nil, muted: nil, reversed: nil,
            gainDb: nil, fades: nil)
        let time = ClipPatternTime(clip: clip, clock: clock)
        precondition(time.firstSpan == 3_000...117_000)
        precondition(time.snappedNoteTick(at: 94_350, within: 360...2_640, scale: scale, bypass: false).tick == 2_220)
        precondition(time.snappedNoteTick(at: 94_350, within: 360...2_640, scale: scale, bypass: true).tick == 2_187)
        precondition(time.snappedNoteTick(at: 94_350, within: 360...2_219, scale: scale, bypass: false).tick == 2_160)
        precondition(time.visibleSubdivisionTicks(at: 2_220, scale: scale) == 60)
        precondition(time.visibleSubdivisionTicks(at: 2_220, scale: scale / 2) == 120)
    }

    private static func checkClipSnapPriority() {
        let clock = ProjectClock()
        let geometry = TimelineClipSnapGeometry(clock: clock, scale: 160, sampleRate: 48_000)
        let clip = SoundDeskProject.Clip(id: UUID(), assetId: UUID(), name: "MIDI pattern", startFrame: 24_000,
            lengthFrames: 21_000, sourceOffsetFrame: nil, stretch: nil, repeat: nil, color: nil,
            muted: nil, reversed: nil, gainDb: nil, fades: nil)
        let track = UUID()
        let sources = [TimelineClipPlacement.MoveSource(clip: clip, track: track, neighbors: [clip])]
        let points = 70_350.0 / 300
        let move = TimelineClipPlacement.moveWithinTracks(sources, translation: points, geometry: geometry,
                                                         free: false, copy: false)
        let copy = TimelineClipPlacement.moveWithinTracks(sources, translation: points, geometry: geometry,
                                                         free: false, copy: true)
        let free = TimelineClipPlacement.moveWithinTracks(sources, translation: points, geometry: geometry,
                                                         free: true, copy: false)
        precondition(move.placement?.clips.first?.frame == 96_000 && move.snap?.frame == 96_000)
        precondition(copy.placement?.clips.first?.frame == 96_000 && copy.snap?.frame == 96_000)
        precondition(copy.placement?.clips.first?.id == sources[0].copyID)
        precondition(free.placement?.clips.first?.frame == 94_350 && free.snap == nil)
        let group = geometry.delta(70_350, minimum: -24_000, maximum: 120_000,
            edges: [(frames: [24_000, 45_000], anchors: [94_350]), (frames: [32_000, 32_600], anchors: [])])
        precondition(group?.delta == 72_000 && group?.frame == 96_000)
        let boundaryGeometry = TimelineClipSnapGeometry(clock: clock, scale: 224, sampleRate: 48_000)
        let boundary = boundaryGeometry.delta(0, minimum: -10_000, maximum: 10_000,
                                               edges: [(frames: [25_500], anchors: [25_550])])
        precondition(boundary?.delta == 50 && boundary?.frame == 25_550)

        let position = 94_350.0 / 300
        let created = geometry.patternStart(at: position, clips: [clip], snapClips: [clip], free: false)
        let unsnapped = geometry.patternStart(at: position, clips: [clip], snapClips: [clip], free: true)
        precondition(created?.frame == 96_000 && created?.target == 96_000)
        precondition(unsnapped?.frame == 94_350 && unsnapped?.target == nil)
        precondition(geometry.patternStart(at: 25_000 / 300, clips: [clip], snapClips: [clip], free: false) == nil)
        var adjacent = clip
        adjacent.startFrame = 25_550
        let anchor = boundaryGeometry.patternStart(at: 25_500.0 * 224 / 48_000,
                                                   clips: [], snapClips: [adjacent], free: false)
        precondition(anchor?.frame == 25_550 && anchor?.target == 25_550)

        let trim = geometry.edgeDelta(-85.5, from: 120_000, snap: true, limits: 90_000...130_000)
        let bypass = geometry.edgeDelta(-85.5, from: 120_000, snap: false, limits: 90_000...130_000)
        let clamped = geometry.edgeDelta(-85.5, from: 120_000, snap: true, limits: 95_000...130_000)
        precondition(trim.frames == -24_000 && trim.target == 96_000)
        precondition(bypass.frames == -25_650 && bypass.target == nil)
        precondition(clamped.frames == -25_000 && clamped.target == nil)

        let repeated = SoundDeskProject.Clip(id: UUID(), assetId: clip.assetId, name: clip.name, startFrame: 3_000,
            lengthFrames: 43_000, sourceOffsetFrame: nil, stretch: nil, repeat: .init(lengthFrames: 19_000, phaseFrame: 4_000),
            color: nil, muted: nil, reversed: nil, gainDb: nil, fades: nil)
        func loop(_ frame: Double, left: Bool = false, free: Bool = false,
                  limits: ClosedRange<UInt64> = 22_000...120_000) -> (frames: Int64, target: Double?) {
            let origin = Double(left ? repeated.startFrame : repeated.endFrame)
            return geometry.editEdge((frame - origin) / 300, clip: repeated, left: left, kind: .repeat,
                                     free: free, limits: limits)
        }
        let cycle = loop(41_800)
        precondition(cycle.frames == -5_000 && cycle.target == 41_000)
        precondition(loop(42_800).target == 41_000)
        precondition(loop(42_801).target == 42_000)
        precondition(loop(41_800, limits: 41_500...120_000).target == 42_000)
        precondition(loop(41_000, limits: 41_500...120_000).target == nil)
        let freeLoop = loop(41_800, free: true)
        precondition(freeLoop.frames == -4_200 && freeLoop.target == nil)
        precondition(loop(46_000).target == nil)
        let leadingCycle = loop(7_300, left: true, limits: 0...27_000)
        precondition(leadingCycle.frames == 5_000 && leadingCycle.target == 8_000)

        var feedback = TimelineSnapFeedback<Double>()
        precondition(feedback.reached(move.snap?.frame))
        precondition(!feedback.reached(copy.snap?.frame))
        precondition(!feedback.reached(free.snap?.frame))
        precondition(feedback.reached(trim.target))
        precondition(!feedback.reached(trim.target))
        precondition(feedback.reached(cycle.target))
        precondition(!feedback.reached(loop(42_800).target))
        precondition(!feedback.reached(freeLoop.target))
        precondition(feedback.reached(cycle.target))
        let exact = clock.snappedGridFrame(96_000, within: 0...120_000, scale: 160, bypass: false)
        precondition(exact.frame == 96_000 && exact.target == 96_000)

        var pitch = TimelineSnapFeedback<Int>()
        pitch.reset(to: 60)
        precondition(!pitch.reached(60))
        precondition(pitch.reached(61))
        precondition(!pitch.reached(61))
        precondition(pitch.reached(59))
        precondition(pitch.reached(60))
    }

    private static func checkLoopBandPointer() {
        var pointer = TimelineLoopBand.Pointer()
        func release(at x: CGFloat) -> TimelineLoopBand.Pointer.Release {
            pointer.release(.zero, hit: .init(at: x, start: 20, end: 100))
        }
        precondition(release(at: 15) == .toggle)
        precondition(release(at: 103) == .toggle)
        precondition(release(at: 50) == .toggle)
        precondition(release(at: 10) == .seek)
        precondition(release(at: 110) == .seek)
        pointer.move(CGSize(width: 5, height: 0))
        pointer.move(.zero)
        precondition(release(at: 20) == .editRange)
        precondition(release(at: 20) == .toggle)
        precondition(pointer.release(CGSize(width: 0, height: 5), hit: .body) == .editRange)
        precondition(release(at: 110) == .seek)
    }

    @MainActor private static func checkMIDINoteCursors() {
        let leading = MIDINoteDragMode(x: 5, width: 36)
        let middle = MIDINoteDragMode(x: 18, width: 36)
        let trailing = MIDINoteDragMode(x: 31, width: 36)
        precondition(leading == .leading && middle == .move && trailing == .trailing)
        precondition(MIDINoteDragMode(x: 1, width: 2) == .move)
        precondition(middle.cursor(dragging: false) == .openHand)
        precondition([false, true, false].map { middle.cursor(dragging: true, option: $0) } ==
                     [.closedHand, .dragCopy, .closedHand])
        for edge in [leading, trailing] {
            precondition(edge.cursor(dragging: false) == .resizeLeftRight)
            precondition(edge.cursor(dragging: true, option: true) == .resizeLeftRight)
            precondition(!edge.copiesNotes(option: true))
        }
    }

    private static func checkPageFramePadding() {
        let layout = SoundDeskPageFrame.Layout(visible: true, width: 12)
        precondition(layout.topPadding(topBarHeight: nil) == 0)
        precondition(layout.topPadding(topBarHeight: 20) == 0)
        precondition(layout.topPadding(topBarHeight: 12) == 0)
        precondition(layout.topPadding(topBarHeight: 8) == 4)
        precondition(layout.topPadding(topBarHeight: 0) == 12)
        precondition(SoundDeskPageFrame.Layout(visible: false, width: 12).topPadding(topBarHeight: 0) == 0)
    }

    private static func checkPianoKeys() {
        let keyboard = PianoKeyboard(width: 52, rowHeight: 20)
        let pitches = PianoKeyboard.pitches
        precondition(Set(pitches.map(MIDIPitch.spokenName)).count == 128)
        precondition(MIDIPitch.spokenName(0) == "C minus 1")
        precondition(MIDIPitch.spokenName(61) == "C sharp 4")
        precondition(MIDIPitch.spokenName(127) == "G 9")
        for pitch in pitches {
            let key = keyboard.keyBounds(pitch)
            precondition(key.minY >= 0 && key.maxY <= keyboard.height)
            precondition(keyboard.pitch(at: CGPoint(x: 12, y: keyboard.rowY(pitch) + 10)) == pitch)
        }
        let sharp = keyboard.keyBounds(61)
        precondition(sharp.width == 26)
        precondition(keyboard.pitch(at: CGPoint(x: 25, y: sharp.midY + 5)) == 61)
        precondition(keyboard.pitch(at: CGPoint(x: 27, y: sharp.midY + 5)) == 60)
        precondition(keyboard.pitch(at: CGPoint(x: 27, y: sharp.midY - 5)) == 62)
        precondition(keyboard.offset(revealing: 127, from: 40, viewport: 200) == 0)
        precondition(keyboard.offset(revealing: 0, from: 40, viewport: 200) == keyboard.height - 200)
        precondition(keyboard.offset(revealing: 61, from: sharp.minY - 20, viewport: 80) == nil)
        precondition(MIDIPitch.previewPitch(10, transpose: -24) == 0)
        precondition(MIDIPitch.previewPitch(120, transpose: 24) == 127)
        precondition(MIDIPitch.previewPitch(60, transpose: 12) == 72)
    }

    private static func checkBeatValueEditing() {
        let pitch = BeatValue.pitch
        for note in UInt8(0)...UInt8(127) {
            precondition(pitch.parse(pitch.label(note)) == note)
        }
        precondition(pitch.label(60) == "C4" && pitch.label(51) == "D3#")
        precondition(pitch.parse("d#3") == 51 && pitch.parse("D3♯") == 51)
        precondition(pitch.parse("G#9") == nil && pitch.parse("C-2") == nil && pitch.parse("D##3") == nil)
        precondition(pitch.dragged(from: 60, by: 4) == 61 && pitch.dragged(from: 60, by: -4) == 59)
        let velocity = BeatValue.velocity
        precondition(velocity.parse(" 127 ") == 127 && velocity.parse("0") == nil && velocity.parse("1.5") == nil)
        precondition(velocity.dragged(from: 100, by: 1_000) == 127)
        precondition(velocity.dragged(from: 100, by: -1_000) == 1)
    }

    private static func checkBeatScrollWindow() {
        let viewport = 801.0
        let stepWidth = 2.5
        let count = 100_000
        let page = BeatHorizontalWindow.pageWidth
        let start = BeatHorizontalWindow(offset: 5 * page)
        precondition(start == .init(offset: 6 * page - 0.1))
        precondition(BeatHorizontalWindow(offset: -12) == .init(offset: 0))

        let next = BeatHorizontalWindow(offset: 6 * page)
        let before = start.columns(viewport: viewport, stepWidth: stepWidth, count: count)
        let after = next.columns(viewport: viewport, stepWidth: stepWidth, count: count)
        let firstVisible = Int(floor(6 * page / stepWidth))
        let lastVisible = Int(ceil((6 * page + viewport) / stepWidth)) - 1
        precondition(before.contains(firstVisible) && before.contains(lastVisible))
        precondition(after.contains(firstVisible) && after.contains(lastVisible))
        precondition(after.count <= Int(ceil((viewport + 3 * page) / stepWidth)) + 1)
        precondition(next.columns(viewport: viewport, stepWidth: stepWidth, count: firstVisible + 1).upperBound
                     == firstVisible + 1)
        precondition(next.columns(viewport: viewport, stepWidth: stepWidth, count: 12).isEmpty)
    }

    private static func checkBeatStepHandoff() {
        let track = UUID()
        let clip = UUID()
        let first = BeatStepID(subtrack: track, tick: 0)
        let next = BeatStepID(subtrack: track, tick: 240)
        let untouched = BeatStepID(subtrack: UUID(), tick: 240)
        let saved: [BeatStepID: UInt8] = [first: 80, untouched: 70]
        let changes: [TimelineClipPlacement.EditorEdit.Step] = [
            .init(id: first.subtrack, tick: first.tick, velocity: nil),
            .init(id: next.subtrack, tick: next.tick, velocity: 100)
        ]
        var draft = saved
        draft.apply(changes)
        let request = TimelineClipPlacement.EditorEdit(operation: .beatSteps, clip: clip, steps: changes)
        var pending = saved
        pending.apply(request.beatStepChanges ?? [])
        precondition(draft == [next: 100, untouched: 70] && draft == pending)
        let remove = TimelineClipPlacement.EditorEdit(operation: .beatStep, clip: clip, id: next.subtrack, tick: next.tick)
        pending.apply(remove.beatStepChanges ?? [])
        precondition(pending == [untouched: 70])
    }

    @MainActor
    private static func checkEditorMarquee(clip: SoundDeskProject.Clip) {
        var next = clip
        next.id = UUID()
        next.startFrame = clip.endFrame + 4_000
        let initial = TimelineClipMarquee.Selection(ids: [clip.id], primary: clip.id)
        var selection = initial
        var active = false
        let controls = EditorClipControls(active: Binding(get: { active }, set: { active = $0 }),
            cancellation: 0, readSelection: { selection }, isSelected: { selection.ids.contains($0) },
            select: { selection = $0 }, moveSources: { _, _ in [] },
            preview: { _ in nil }, commit: { _ in preconditionFailure("A marquee must not edit clips") })
        var gesture = EditorClipGestures()
        let viewport = CGSize(width: 210, height: 19)
        let clips = [clip, next]
        precondition(!gesture.beginMarquee(at: CGPoint(x: 40, y: 8), offset: 0, size: viewport,
            pointsPerFrame: 0.001, clips: clips, toggles: false, controls: controls))
        precondition(!active)
        precondition(gesture.beginMarquee(at: CGPoint(x: 145, y: 8), offset: 0, size: viewport,
            pointsPerFrame: 0.001, clips: clips, toggles: false, controls: controls))
        gesture.updateMarquee(to: CGPoint(x: 160, y: 8), offset: 0, clips: clips, controls: controls)
        precondition(active && selection.ids == [next.id])
        gesture.end(controls, restoreSelection: true)
        precondition(!active && selection == initial && gesture.rectangle == nil)
    }

    private static func checkKnobFineDrag() {
        for stepped in [false, true] {
            var motion = KnobDragMotion()
            let normal = motion.position(at: -24, fine: false, initial: 0.2, previous: 0.2,
                                         reset: 0.2, stepped: stepped)!
            precondition(abs(normal - 0.45) < 1e-12)
            precondition(motion.position(at: -24, fine: true, initial: 0.2, previous: normal,
                                         reset: 0.2, stepped: stepped) == nil)
            let fine = motion.position(at: -36, fine: true, initial: 0.2, previous: normal,
                                       reset: 0.2, stepped: stepped)!
            precondition(abs(fine - 0.4625) < 1e-12)
            precondition(motion.position(at: -36, fine: false, initial: 0.2, previous: fine,
                                         reset: 0.2, stepped: stepped) == nil)
            let resumed = motion.position(at: -48, fine: false, initial: 0.2, previous: fine,
                                          reset: 0.2, stepped: stepped)!
            precondition(abs(resumed - 0.5875) < 1e-12)
        }

        var nearReset = KnobDragMotion()
        precondition(nearReset.position(at: -2, fine: false, initial: 0.5, previous: 0.5,
                                        reset: 0.5, stepped: false) == 0.5)
        precondition(nearReset.position(at: -3, fine: true, initial: 0.5, previous: 0.5,
                                        reset: 0.5, stepped: false) == 0.5)
    }

    private static func checkControlDetents() {
        let unity = 0.8
        let marks = [0, 0.56, 0.72, unity, 1]
        let nearUnity = ControlDetents.snappedPosition(0.792, to: unity, travel: 200)
        precondition(nearUnity == unity)
        precondition(ControlDetents.reachesIndicator(from: 0.78, to: nearUnity, at: marks))
        precondition(!ControlDetents.reachesIndicator(from: nearUnity, to: unity, at: marks))

        let nearAnotherMark = ControlDetents.snappedPosition(0.718, to: unity, travel: 200)
        precondition(nearAnotherMark == 0.718)
        precondition(ControlDetents.reachesIndicator(from: 0.73, to: nearAnotherMark, at: marks))
        precondition(!ControlDetents.reachesIndicator(from: 0.73, to: 0.725, at: marks))
        precondition(ControlDetents.snappedPosition(0.815, to: unity, travel: 200) == 0.815)
        precondition(ControlDetents.snappedPosition(0.792, to: unity, travel: 2000) == 0.792)

        let frequency = EffectKnobSpec.frequency().withReset(375)
        let reset = frequency.position(375)
        precondition(ControlDetents.snappedPosition(reset + 0.02, to: reset, travel: 96) == reset)
        precondition(ControlDetents.snappedPosition(-0.1, to: 0, travel: 96) == 0)
        precondition(ControlDetents.snappedPosition(0.99, to: 1, travel: 96) == 1)
        let highPass = EffectKnobSpec.frequency(reset: 30, editRange: 20...237.9)
        let lowPass = EffectKnobSpec.frequency(reset: 20_000, editRange: 237.9...20_000)
        for cutoff in [highPass, lowPass] {
            precondition(cutoff.range == frequency.range && cutoff.position(238) == frequency.position(238))
        }
        precondition(highPass.reset == 30 && lowPass.reset == 20_000)
        precondition(abs(highPass.adjusting(100, by: 1) - 100 * exp2(1.0 / 24)) < 0.000_001)
        precondition(abs(lowPass.adjusting(1000, by: -1) - 1000 * exp2(-1.0 / 24)) < 0.000_001)
        precondition(highPass.value(at: 1) == 237.9 && highPass.adjusting(237, by: 1) == 237.9)
        precondition(lowPass.value(at: 0) == 237.9 && lowPass.adjusting(238, by: -1) == 237.9)
    }

    private static func checkCatalogQKnobs() {
        let cases: [(String, Int?)] = [
            ("daw.auto-filter", nil), ("daw.filter", nil),
            ("daw.eq3", 0), ("daw.eq3", 2), ("daw.multiband-eq", 0),
        ]
        let locale = Locale(identifier: "en_US")
        let next = exp2(1.0 / 24)
        for (type, band) in cases {
            let layout = EffectLayout(type: type)
            let knob = layout.knob("q", band: band)!
            let readout = layout.readout("q", spec: knob)!
            precondition(knob.scale == .resonance && knob.supportsArrowKeys && !knob.hasSteppedDrag)
            precondition(knob.range == 0.1...10 && knob.reset == 1 / sqrt(2))
            precondition(abs(knob.value(at: 0.25) - 0.1 * sqrt(10)) < 1e-12)
            precondition(abs(knob.position(1) - 0.5) < 1e-12)
            precondition(knob.adjusting(1, by: 1) == next)
            precondition(abs(knob.adjusting(next, by: -1) - 1) < 1e-12)
            precondition(knob.adjusting(10, by: 1) == 10 && knob.adjusting(0.1, by: -1) == 0.1)
            precondition(readout.endpoints! == ("0.1", "10"))
            precondition(readout.label(next, locale: locale) == "Q 1.03")
            precondition(readout.input("Q 1.03", locale: locale) == 1.03)
        }
        let amount = ModulationAmount(parameter: "resonance", limit: 10)
        precondition(amount.knob.supportsArrowKeys && amount.knob.value(at: 0.5) == 0)
        precondition(abs(amount.knob.adjusting(0.9, by: 1) - (next - 0.1)) < 1e-12)
        precondition(amount.label(-2.5, locale: locale) == "Q -2.50")
    }

    private static func checkCatalogDriveKnobs() {
        let fields: [(String, String, ClosedRange<Double>, Double, Double)] = [
            ("daw.drive", "gain", 0...1, 0.2, 0.01),
            ("daw.drive-v2", "gain", 0...1, 0.2, 0.01),
            ("daw.harmonic-lift", "drive", 0...1, 0, 0.01),
            ("daw.plate-reverb", "drive_db", 0...12, 2.4, 0.12),
            ("daw.bitcrusher", "drive_db", 0...24, 0, 0.1),
            ("daw.saturator", "drive_db", -36...36, 0, 0.1),
            ("daw.exciter", "gain", -1...1, 0, 0.01),
        ]
        for (type, field, range, reset, step) in fields {
            let layout = EffectLayout(type: type)
            let knob = layout.knob(field, band: type == "daw.exciter" ? 0 : nil)!
            let readout = layout.readout(field, spec: knob)
            precondition(readout == .drive(range) && knob.reset == reset)
            precondition(knob.supportsArrowKeys && !knob.hasSteppedDrag)
            precondition(abs(knob.adjusting(0, by: 1) - step) < 0.000_001)
            precondition(knob.value(at: 0) == range.lowerBound && knob.value(at: 1) == range.upperBound)
            precondition(knob.position(0) == (range.lowerBound < 0 ? 0.5 : 0))
        }
        let asymmetric = EffectKnobSpec.drive(-12...24, reset: 3, step: 0.25)
        precondition(asymmetric.position(-6) == 0.25 && asymmetric.position(12) == 0.75)
        precondition(asymmetric.value(at: 0.25) == -6 && asymmetric.value(at: 0.75) == 12)
        precondition(asymmetric.withReset(4).center == 0 && asymmetric.adjusting(23.9, by: 1) == 24)
    }

    private static func checkCatalogFrequencyKnobs() {
        let fields: [(String, String, ClosedRange<Double>)] = [
            ("daw.filter", "frequency_hz", 20...20_000), ("daw.auto-filter", "frequency_hz", 20...20_000),
            ("daw.eq3", "frequency_hz", 20...20_000), ("daw.multiband-eq", "frequency_hz", 20...20_000),
            ("daw.exciter", "frequency_hz", 20...20_000),
            ("daw.drive", "color_frequency_hz", 250...2000), ("daw.drive-v2", "color_frequency_hz", 250...2000),
            ("daw.stereo-spread", "lower_frequency_hz", 20...20_000),
            ("daw.stereo-spread", "upper_frequency_hz", 20...20_000),
            ("daw.ott", "low_frequency_hz", 20...2000), ("daw.ott", "high_frequency_hz", 200...20_000),
            ("daw.plate-reverb", "highpass_hz", 20...1000), ("daw.plate-reverb", "lowpass_hz", 500...15_000),
            ("daw.ambient-reverb", "lowpass_hz", 500...15_000),
            ("daw.auto-filter", "rate_hz", 0.01...20), ("daw.chorus", "rate_hz", 0.05...10)
        ]
        let factor = exp2(1.0 / 24)
        func check(_ spec: EffectKnobSpec?, range: ClosedRange<Double>) {
            guard let spec else { preconditionFailure("Missing catalog frequency knob") }
            precondition(spec.isFrequency && spec.range == range)
            let midpoint = sqrt(range.lowerBound * range.upperBound)
            precondition(abs(spec.position(midpoint) - 0.5) < 0.000_001)
            precondition(abs(spec.adjusting(midpoint, by: 1) / midpoint - factor) < 0.000_001)
        }
        for (type, field, range) in fields {
            check(EffectLayout(type: type).knob(field, band: nil), range: range)
        }
        for (band, range) in [20.0...250, 250...500, 500...2000, 2000...4000, 4000...6000, 6000...12_000].enumerated() {
            check(EffectLayout(type: "daw.harmonic-lift").knob("frequency_hz", band: band), range: range)
        }
        let tone = EffectLayout(type: "daw.ambient-reverb").knob("tone", band: nil)
        precondition(tone?.isFrequency == true && tone?.range == 0...1)
        precondition(abs((tone?.adjusting(0.5, by: 1) ?? 0) - (70 * factor - 20) / 100) < 0.000_001)
        for (type, lowField, highField) in [("daw.ott", "low_frequency_hz", "high_frequency_hz"),
                                           ("daw.stereo-spread", "lower_frequency_hz", "upper_frequency_hz")] {
            let layout = EffectLayout(type: type)
            let values: [String: EffectValue] = [lowField: .number(530), highField: .number(670)]
            let low = layout.knob(lowField, band: nil, values: values)
            let high = layout.knob(highField, band: nil, values: values)
            precondition(low?.value(at: 1) == 669 && high?.value(at: 0) == 531)
            precondition(low?.range == layout.knob(lowField, band: nil)?.range &&
                         high?.range == layout.knob(highField, band: nil)?.range)
        }
    }

    static func checkPlotDrags() {
        let size = CGSize(width: 100, height: 100)
        let eq = EffectPlotControl(kind: .equalizer, name: "Band 1",
                                          values: ["frequency_hz": 1000, "gain_db": 0, "q": 1])
        var drag = EffectPlotDrag(control: eq, point: .zero, command: false)
        drag.move(to: CGPoint(x: 10, y: 2), size: size, modifiers: [])
        let frequency = drag.values["frequency_hz"]
        precondition(frequency == 1000 * pow(1000, 0.1) && drag.values["gain_db"] == 0)
        drag.move(to: CGPoint(x: 10, y: 17), size: size, modifiers: [])
        let gain = drag.values["gain_db"] ?? 0
        precondition(abs(gain + 1.44) < 0.000_001 && drag.values["frequency_hz"] == frequency)
        let before = drag.values
        drag.updateModifiers(.command, size: size)
        precondition(drag.values == before)
        drag.move(to: CGPoint(x: 20, y: 17), size: size, modifiers: [.command, .shift])
        precondition(drag.values["q"] == pow(100, 0.01) && drag.values["gain_db"] == gain)
        let afterQ = drag.values
        drag.updateModifiers([], size: size)
        precondition(drag.values == afterQ)
        drag.move(to: CGPoint(x: 20, y: 7), size: size, modifiers: [])
        precondition(abs((drag.values["gain_db"] ?? 0) - gain - 4.8) < 0.000_001 && drag.values["q"] == afterQ["q"])

        let dynamics = EffectPlotControl(kind: .dynamics, name: "Curve",
                                                 values: ["threshold_db": -24, "ratio": 4])
        drag = EffectPlotDrag(control: dynamics, point: .zero, command: false)
        drag.move(to: CGPoint(x: 10, y: -10), size: size, modifiers: [.command])
        precondition(drag.values["threshold_db"] == -24 && (drag.values["ratio"] ?? 4) < 4)
        let ratio = drag.values["ratio"]
        drag.move(to: CGPoint(x: 20, y: -20), size: size, modifiers: [.command, .option])
        precondition(drag.values["threshold_db"] == -24 && drag.values["ratio"] == ratio)
        drag.move(to: CGPoint(x: 30, y: -30), size: size, modifiers: [.option, .shift])
        precondition(abs((drag.values["threshold_db"] ?? 0) + 23.16) < 0.000_001 && drag.values["ratio"] == ratio)

        let crossover = EffectPlotControl(kind: .crossover, band: 1, bandID: UUID(), name: "Crossover",
                                                   values: ["upper_hz": 400], frequencyBounds: 201...999)
        drag = EffectPlotDrag(control: crossover, point: .zero, command: false)
        drag.move(to: CGPoint(x: 200, y: 20), size: size, modifiers: [])
        precondition(drag.values["upper_hz"] == 999)
        drag.move(to: CGPoint(x: -200, y: 20), size: size, modifiers: [])
        precondition(drag.values["upper_hz"] == 201)
        let threshold = EffectPlotControl(kind: .threshold, name: "Band 1", values: ["threshold_db": -30])
        drag = EffectPlotDrag(control: threshold, point: .zero, command: false)
        drag.move(to: CGPoint(x: 50, y: -10), size: size, modifiers: [.shift])
        precondition(abs((drag.values["threshold_db"] ?? 0) + 29.1) < 0.000_001)
    }

    @MainActor
    private static func checkPlotBandDeletion() {
        final class PlotWindow: NSWindow {
            override var isKeyWindow: Bool { true }
        }

        _ = NSApplication.shared
        let frame = CGRect(x: 0, y: 0, width: 120, height: 120)
        let window = PlotWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let plot = EffectPlotInput.Monitor(frame: frame)
        window.contentView = plot
        let band = UUID()
        let neighbor = UUID()
        let secondBand = UUID()
        let regions = [
            EffectPlotRegion(control: .init(kind: .equalizer, band: 1, bandID: band, name: "Band 2", values: [:]),
                                     rect: CGRect(x: 20, y: 20, width: 20, height: 20), help: ""),
            EffectPlotRegion(control: .init(kind: .crossover, band: 0, bandID: neighbor, name: "Crossover", values: [:]),
                                     rect: CGRect(x: 45, y: 20, width: 6, height: 70), help: ""),
            EffectPlotRegion(control: .init(kind: .equalizer, band: 2, bandID: secondBand, name: "Band 3", values: [:]),
                                     rect: CGRect(x: 65, y: 20, width: 20, height: 20), help: "")
        ]
        var selection: [EffectPlotControl.ID] = []
        var removed: [UUID] = []
        var removedGroups: [[UUID]] = []
        var targets: [[UUID]] = []
        var powerEdits: [Bool] = []
        var power = [band: true, secondBand: false]
        func refresh(removable: Bool = true, pending: Bool = false) {
            plot.input = .init(chart: frame, regions: regions, editable: true, editPending: pending,
                               canRemoveBand: removable, selected: selection, select: { selection = $0 },
                               hover: { _ in }, preview: { _ in }, commit: { _ in }, removeBand: { removed.append($0) },
                               bandActions: .init(enabled: power, setEnabled: { ids, enabled in
                                   targets.append(ids)
                                   powerEdits.append(enabled)
                                   for id in ids { power[id] = enabled }
                               }, remove: { ids in
                                   removedGroups.append(ids)
                                   removed.append(contentsOf: ids)
                               }))
        }
        func mouse(_ type: NSEvent.EventType, _ point: CGPoint, modifiers: NSEvent.ModifierFlags = []) -> NSEvent {
            NSEvent.mouseEvent(with: type, location: plot.convert(point, to: nil), modifierFlags: modifiers, timestamp: 0,
                               windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 0)!
        }
        func delete(forward: Bool = false, repeatKey: Bool = false, modifiers: NSEvent.ModifierFlags = []) -> NSEvent {
            let character = forward ? "\u{f728}" : "\u{7f}"
            return NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0,
                                    windowNumber: window.windowNumber, context: nil, characters: character,
                                    charactersIgnoringModifiers: character, isARepeat: repeatKey,
                                    keyCode: forward ? 117 : 51)!
        }
        func handle(_ event: NSEvent, mouseButtonDown: Bool = false) -> NSEvent? {
            plot.handle(event, mouseButtonDown: mouseButtonDown)
        }

        refresh()
        let point = CGPoint(x: 30, y: 30)
        precondition(plot.bandContextMenu(at: CGPoint(x: 48, y: 30)) == nil)
        precondition(plot.bandContextMenu(at: CGPoint(x: 80, y: 80)) == nil)
        let enabledMenu = plot.bandContextMenu(at: point)!
        precondition(enabledMenu.items.map(\.title) == ["Disable", "Remove"])
        let disable = enabledMenu.items[0]
        precondition(NSApp.sendAction(disable.action!, to: disable.target, from: disable))
        precondition(powerEdits == [false])
        refresh()
        let disabledMenu = plot.bandContextMenu(at: point)!
        precondition(disabledMenu.items.map(\.title) == ["Enable", "Remove"])
        let enable = disabledMenu.items[0]
        let remove = disabledMenu.items[1]
        precondition(NSApp.sendAction(remove.action!, to: remove.target, from: remove))
        precondition(removed == [band])
        removed.removeAll()
        precondition(NSApp.sendAction(enable.action!, to: enable.target, from: enable))
        precondition(powerEdits == [false, true])
        refresh(pending: true)
        precondition(plot.bandContextMenu(at: point) == nil)
        refresh()
        precondition(handle(mouse(.leftMouseDown, point)) == nil && selection.isEmpty)
        precondition(plot.bandContextMenu(at: point) == nil)
        refresh()
        precondition(handle(delete()) == nil && removed.isEmpty, "A held point cannot delete its strip")
        precondition(handle(mouse(.leftMouseUp, point)) == nil && window.firstResponder === plot)
        precondition(selection.map(\.band) == [band])
        let otherPoint = CGPoint(x: 75, y: 30)
        func click(_ point: CGPoint, shift: Bool) {
            refresh()
            let modifiers: NSEvent.ModifierFlags = shift ? .shift : []
            precondition(handle(mouse(.leftMouseDown, point, modifiers: modifiers)) == nil)
            precondition(handle(mouse(.leftMouseUp, point, modifiers: modifiers)) == nil)
        }
        click(otherPoint, shift: true)
        precondition(selection.map(\.band) == [band, secondBand])
        refresh()
        let groupMenu = plot.bandContextMenu(at: point)!
        let groupDisable = groupMenu.items[0]
        precondition(groupDisable.title == "Disable")
        precondition(NSApp.sendAction(groupDisable.action!, to: groupDisable.target, from: groupDisable))
        precondition(targets.last == [band, secondBand] && power == [band: false, secondBand: false])
        refresh()
        let groupEnable = plot.bandContextMenu(at: otherPoint)!.items[0]
        precondition(groupEnable.title == "Enable")
        precondition(NSApp.sendAction(groupEnable.action!, to: groupEnable.target, from: groupEnable))
        precondition(targets.last == [band, secondBand] && power == [band: true, secondBand: true])
        let groupRemove = groupMenu.items[1]
        precondition(NSApp.sendAction(groupRemove.action!, to: groupRemove.target, from: groupRemove))
        precondition(removedGroups.last == [band, secondBand])
        removed.removeAll()
        precondition(handle(delete()) == nil && removedGroups.last == [band, secondBand])
        precondition(removed == [band, secondBand])
        removed.removeAll()
        click(point, shift: true)
        precondition(selection.map(\.band) == [secondBand])
        click(otherPoint, shift: true)
        precondition(selection.isEmpty)
        click(otherPoint, shift: false)
        click(point, shift: true)
        precondition(selection.map(\.band) == [secondBand, band])
        click(point, shift: false)
        precondition(selection.map(\.band) == [band])
        refresh()
        precondition(handle(delete(), mouseButtonDown: true) == nil && removed.isEmpty,
                     "An unrelated mouse press must block deletion")
        precondition(handle(delete(repeatKey: true)) == nil && removed.isEmpty)
        precondition(handle(delete(modifiers: .command)) != nil && removed.isEmpty)
        refresh(pending: true)
        precondition(handle(delete()) == nil && removed.isEmpty)
        refresh(removable: false)
        precondition(handle(delete()) == nil && removed.isEmpty, "A required strip is protected")
        refresh()
        precondition(handle(delete()) == nil && removed == [band])

        let boundary = CGPoint(x: 48, y: 40)
        precondition(handle(mouse(.leftMouseDown, boundary)) == nil)
        precondition(handle(mouse(.leftMouseUp, boundary)) == nil)
        refresh()
        precondition(handle(delete(forward: true)) == nil && removed == [band, neighbor])
        let start = CGPoint(x: 10, y: 10)
        let both = CGPoint(x: 90, y: 60)
        precondition(handle(mouse(.leftMouseDown, start)) == nil)
        precondition(handle(mouse(.leftMouseDragged, both)) == nil)
        precondition(selection.map(\.band) == [band, secondBand])
        precondition(handle(mouse(.leftMouseUp, both)) == nil)
        refresh()
        let one = CGPoint(x: 40, y: 50)
        precondition(handle(mouse(.leftMouseDown, start, modifiers: .shift)) == nil)
        precondition(handle(mouse(.leftMouseDragged, one)) == nil)
        precondition(selection.map(\.band) == [secondBand])
        precondition(handle(mouse(.leftMouseUp, one)) == nil)
        refresh()
        let empty = CGPoint(x: 90, y: 40)
        precondition(handle(mouse(.leftMouseDown, empty)) == nil)
        precondition(handle(mouse(.leftMouseUp, empty)) == nil && selection.isEmpty)
        refresh()
        precondition(handle(delete()) == nil && removed == [band, neighbor])
        precondition(handle(mouse(.leftMouseDown, CGPoint(x: 130, y: 40))) != nil)
        precondition(handle(delete()) != nil && removed == [band, neighbor])
    }

    private static func checkLowerPaneFocus() {
        precondition(WorkspaceLowerPane.editor.focus(after: .none, inTimeline: true) == .editor)
        precondition(WorkspaceLowerPane.editor.focus(after: .effects, inTimeline: true) == .editor)
        precondition(WorkspaceLowerPane.editor.focus(after: .editor, inTimeline: true) == .editor)
        precondition(WorkspaceLowerPane.none.focus(after: .editor, inTimeline: true) == .timeline)
        precondition(WorkspaceLowerPane.none.focus(after: .effects, inTimeline: true) == .timeline)
        precondition(WorkspaceLowerPane.none.focus(after: .editor, inTimeline: false) == nil)
        precondition(WorkspaceLowerPane.none.focus(after: .none, inTimeline: true) == nil)
        precondition(WorkspaceLowerPane.effects.focus(after: .editor, inTimeline: true) == nil)
    }

    @MainActor
    private static func checkEditCommands() {
        precondition(EditAction.clipboard.map(\.rawValue) == ["Cut", "Copy", "Paste", "Paste Replace"])
        precondition(EditAction.pasteReplace.shortcut.modifiers == [.command, .shift])

        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        let pasteboard = SoundDeskPasteboard(board)
        let token = UUID().uuidString
        pasteboard.writeClipToken(token)
        precondition(pasteboard.clipToken == token && pasteboard.midiNotes == nil)
        let project = UUID()
        let notes = MIDINoteClipboard(project: project, notes: [
            .init(start: 0, end: 120, pitch: 60, velocity: 100),
            .init(start: 240, end: 360, pitch: 64, velocity: 90)
        ])
        precondition(pasteboard.writeNotes(notes))
        precondition(pasteboard.clipToken == nil && pasteboard.midiNotes?.project == project)
        let pasted = pasteboard.midiNotes?.pastedNotes(in: 120..<600) { 120 + $0 }
        precondition(pasted?.map(\.startTick) == [120, 360] && pasted?.map(\.lengthTicks) == [120, 120])
        precondition(notes.pastedNotes(in: 120..<450) { 120 + $0 } == nil,
                     "One out-of-bounds note rejects the whole paste")

        var invoked: [String] = []
        let clips = EditTarget(canPerform: { $0 != .pasteReplace }, perform: { _ in invoked.append("clips") })
        let midi = EditTarget(canPerform: { $0 == .pasteReplace }, perform: { _ in invoked.append("notes") })
        let clipFocus = EditTarget.active(text: nil, focused: nil, workspace: clips)
        precondition(clipFocus?.canPerform(.copy) == true && clipFocus?.canPerform(.pasteReplace) == false)
        clipFocus?.perform(.copy)
        let noteFocus = EditTarget.active(text: nil, focused: midi, workspace: clips)
        precondition(noteFocus?.canPerform(.copy) == false && noteFocus?.canPerform(.pasteReplace) == true)
        noteFocus?.perform(.pasteReplace)
        let field = NSTextView()
        field.string = "Track name"
        let textFocus = EditTarget.active(text: field, focused: midi, workspace: clips)
        precondition(textFocus?.canPerform(.selectAll) == true && textFocus?.canPerform(.pasteReplace) == false)
        textFocus?.perform(.selectAll)
        precondition(field.selectedRange().length == field.string.utf16.count && invoked == ["clips", "notes"])
    }

    @MainActor
    private static func checkEffectMonitor() throws {
        final class SpectrumDisplay: EffectSpectrumDisplay {
            var readings: [[Double]] = []

            func showSpectrum(_ samples: [Double]) { readings.append(samples) }
        }

        let viewport = EffectViewport(CGRect(x: 82, y: 0, width: 240, height: 218))
        precondition(viewport == EffectViewport(CGRect(x: 83, y: 0, width: 240, height: 218)))
        precondition(viewport.intersects(64..<85) && viewport.intersects(319..<600))
        precondition(!viewport.intersects(0..<64) && !viewport.intersects(384..<640))
        let decoder = JSONDecoder()
        let first = try decoder.decode(EffectTelemetry.self, from: Data(#"{"spectrum":[-60,-24]}"#.utf8))
        let next = try decoder.decode(EffectTelemetry.self, from: Data(#"{"spectrum":[-24,-60]}"#.utf8))
        let monitor = EffectMonitor()
        monitor.update(first)
        let display = SpectrumDisplay()
        monitor.spectrumDisplay = display
        monitor.update(first)
        monitor.update(next)
        monitor.update(nil)
        monitor.update(first)
        precondition(display.readings == [[-60, -24], [-24, -60], [], [-60, -24]])
        monitor.spectrumDisplay = nil
        monitor.update(next)
        precondition(display.readings.count == 4)
        monitor.spectrumDisplay = display
        precondition(display.readings.last == [-24, -60])
    }

    private static func checkEffectMonitoringRequests() throws {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let id = UUID()
        func effect(type: String, state: [String: Any]) throws -> SoundDeskProject.Effect {
            let encoded = try JSONSerialization.data(withJSONObject: [
                "id": id.uuidString, "unit": ["type_id": type, "state": state]
            ])
            return try decoder.decode(SoundDeskProject.Effect.self, from: encoded)
        }
        for format in ["vst3", "clap"] {
            let route = ["parameter": "hosted_value", "target": UUID().uuidString]
            let plugin = ["identity": ["format": format], "name": "Fixture \(format)"] as [String: Any]
            var state: [String: Any] = ["plugin": plugin, "enabled": true, "modulations": [route]]
            let installed = try effect(type: "daw.external", state: state)
            let request = EffectTelemetry.Request.monitoring(installed)
            precondition(request == .init(id: id, includeBody: true),
                         "Visible installed \(format) effects with modulation must request live control readings without a catalog entry")

            state["enabled"] = false
            let bypassed = try effect(type: "daw.external", state: state)
            precondition(EffectTelemetry.Request.monitoring(bypassed) == request,
                         "A bypassed hosted effect must keep its modulation assignment dot")

            state["collapsed"] = true
            let collapsed = try effect(type: "daw.external", state: state)
            precondition(EffectTelemetry.Request.monitoring(collapsed) == .init(id: id, includeBody: false),
                         "A collapsed hosted effect must skip hidden control readings")

            state["modulations"] = []
            let idle = try effect(type: "daw.external", state: state)
            precondition(EffectTelemetry.Request.monitoring(idle) == nil,
                         "A bypassed effect with no assignments must skip polling")
        }

        let other = try effect(type: "daw.future-effect", state: [:])
        precondition(EffectTelemetry.Request.monitoring(other) == .init(id: id, includeBody: true),
                     "A newly installed effect must request readings regardless of the effect type")
    }

    private static func checkDynamicsPlotOutput() {
        let output = EffectResponse.Dynamics.plottedOutput
        let response: [Double?] = [-100, -40, -12]
        precondition(output(0, response, -72...12) == -72)
        precondition(output(0.25, response, -72...12) == -56)
        precondition(output(0.75, response, -72...12) == -26)
        precondition(output(1, response, -72...12) == -12)
        precondition(output(0.5, [], -72...12) == nil)
        precondition(output(0.5, [-40, nil], -72...12) == nil)
    }

    @MainActor
    private static func checkLiveEffectResponse() async {
        let loader = EffectResponseLoader()
        let effect = UUID()
        let band = UUID()
        let settings: [String: EffectValue] = ["gain_db": .number(0)]
        let saved = EffectResponseLoader.Request(band: band, settings: settings, preview: nil)
        func draft(_ gain: Double) -> EffectResponseLoader.Request {
            .init(band: band, settings: settings,
                  preview: .init(operation: .parameter, id: effect, parameters: ["gain_db": .number(gain)]))
        }
        var reads: [Double] = []
        var pending: CheckedContinuation<EffectResponse, Never>?
        func load(_ band: UUID?, _ edit: EffectEdit?) async -> EffectResponse {
            reads.append(edit?.parameters?["gain_db"]?.number ?? 0)
            return await withCheckedContinuation {
                precondition(pending == nil, "Only one response calculation runs at a time")
                pending = $0
            }
        }
        func complete(_ gain: Double) {
            let reply = pending
            pending = nil
            reply!.resume(returning: .init(points: [gain]))
        }
        func wait(for condition: () -> Bool) async {
            let deadline = ContinuousClock.now + .seconds(2)
            while !condition() {
                precondition(ContinuousClock.now < deadline, "Timed out waiting for a plot update")
                try? await Task.sleep(for: .milliseconds(1))
            }
        }

        loader.update(saved, load: load)
        await wait { pending != nil }
        complete(0)
        await wait { loader.response(for: saved).points == [0] }
        loader.update(draft(1), load: load)
        await wait { pending != nil }
        loader.update(draft(2), load: load)
        loader.update(draft(3), load: load)
        complete(1)
        await wait { pending != nil }
        precondition(reads == [0, 1, 3], "Skip superseded values between response calculations")
        precondition(loader.response(for: draft(3)).points == [1], "Publish a completed curve while the drag is still moving")
        complete(3)
        await wait { loader.response(for: draft(3)).points == [3] }

        loader.update(draft(4), load: load)
        await wait { pending != nil }
        loader.update(saved, load: load)
        precondition(loader.response(for: saved).points == [0], "Cancel restores the saved response immediately")
        complete(4)
        await wait { pending != nil }
        precondition(loader.response(for: saved).points == [0], "Ignore a preview that finishes after cancellation")
        complete(0)
        loader.stop()
    }

    private static func checkEffectKnobReadouts() {
        let locale = Locale(identifier: "en_US")
        let pitch = EffectKnobReadout.shimmerPitch
        precondition(pitch.label(15, locale: locale) == "+12 st")
        precondition(pitch.label(-1, locale: locale) == "-0.25 st")
        for step in -15...15 {
            let label = pitch.label(Double(step), locale: locale)
            precondition(pitch.input(label, locale: locale) == Double(step))
        }
        let mix = EffectKnobReadout.mix
        precondition(mix.label(0.84, locale: locale) == "84%")
        precondition(mix.input("84%", locale: locale) == 0.84)
        let drive = EffectKnobReadout.drive(-12...24)
        precondition(drive.input("−37,5 %", locale: Locale(identifier: "de_DE")) == -4.5)
        precondition(drive.input("4 % extra", locale: locale) == nil)
        precondition(drive.label(-6, locale: locale) == "-50%")
        precondition(drive.label(12, locale: locale) == "+50%")
        precondition(drive.label(0, locale: locale) == "0%")
        let offsetDrive = EffectKnobReadout.drive(6...30)
        precondition(offsetDrive.label(6, locale: locale) == "0%")
        precondition(offsetDrive.input("50%", locale: locale) == 18)
        precondition(EffectKnobReadout.gain.input("−∞ dB", locale: locale) == -1000)
        let width = ModulationAmount(parameter: "oscillator_width", limit: 100)
        let widthLabel = EffectKnobReadout.modulationAmount(width)
        precondition(widthLabel.label(100, locale: locale) == "+100%")
        precondition(widthLabel.input("−25%", locale: locale) == -25)
        precondition(width.endpoints == ("−100", "+100") && width.knob.position(0) == 0.5)
        let depth = EffectKnobReadout.modulationAmount(.init(parameter: "lfo_depth", limit: 1))
        precondition(depth.input("+50%", locale: locale) == 0.5)
        let timing = EffectKnobReadout.modulationAmount(.init(parameter: "envelope_attack", limit: 6))
        precondition(timing.label(-1, locale: locale) == "×0.5")
        precondition(timing.input("×0.5", locale: locale) == -1)
        precondition(timing.input("×0", locale: locale) == nil)
        let gainAmount = ModulationAmount(parameter: "level", limit: 24).knob
        precondition(abs(gainAmount.value(at: gainAmount.position(-12)) + 12) < 0.001)
        precondition(abs(gainAmount.value(at: gainAmount.position(12)) - 12) < 0.001)

    }

    private static func checkTimingReadoutMotion() {
        let originalBPM = 2.25
        let limits = TimingReadout.tempoLimits(from: originalBPM)
        var tempo = ReadoutMotion()
        precondition(!tempo.move(to: 0, pointsPerStep: 1, fine: false, limits: limits))
        precondition(tempo.move(to: 20, pointsPerStep: 1, fine: false, limits: limits))
        precondition(TimingReadout.tempo(from: originalBPM, units: tempo.units) == 1)
        precondition(tempo.move(to: 17, pointsPerStep: 1, fine: true, limits: limits))
        precondition(TimingReadout.tempo(from: originalBPM, units: tempo.units) == 1)
        precondition(tempo.move(to: 14, pointsPerStep: 1, fine: true, limits: limits))
        precondition(TimingReadout.tempo(from: originalBPM, units: tempo.units) == 2)
        precondition(tempo.move(to: 13, pointsPerStep: 1, fine: false, limits: limits))
        precondition(TimingReadout.tempo(from: originalBPM, units: tempo.units) == 3)

        var signature = ReadoutMotion()
        precondition(signature.move(to: -3, pointsPerStep: 4, fine: false, limits: nil))
        precondition(TimingReadout.signatureNumber(from: 5, numerator: false, units: signature.units) == 5)
        precondition(signature.move(to: -12, pointsPerStep: 4, fine: false, limits: nil))
        precondition(TimingReadout.signatureNumber(from: 4, numerator: true, units: signature.units) == 7)
        precondition(TimingReadout.signatureNumber(from: 4, numerator: false, units: signature.units) == 12)
        precondition(TimingReadout.signatureNumber(from: 5, numerator: false, units: -1) == 4)
        precondition(TimingReadout.signatureNumber(from: .max, numerator: true, units: 1) == .max)
    }

    private static func checkTempoDragMotion() {
        var drag = TempoDragMotion(allowsTimeMove: true)
        precondition(drag.move(to: CGSize(width: 8, height: 2)) == CGSize(width: 8, height: 0))
        precondition(drag.move(to: CGSize(width: 10, height: 13)) == CGSize(width: 10, height: 0))
        precondition(drag.move(to: CGSize(width: 13, height: 16)) == CGSize(width: 10, height: 2))
        precondition(drag.move(to: CGSize(width: 18, height: 20)) == CGSize(width: 10, height: 6))
        precondition(drag.move(to: CGSize(width: 28, height: 20)) == CGSize(width: 13, height: 6))

        var openingTempo = TempoDragMotion(allowsTimeMove: false)
        precondition(openingTempo.move(to: CGSize(width: 30, height: 4)) == CGSize(width: 0, height: 4))
        precondition(openingTempo.move(to: CGSize(width: 60, height: -6)) == CGSize(width: 0, height: -6))
    }

    private static func checkTrackMovePreview(_ project: SoundDeskProject) {
        let tracks = project.tracks
        let group = SoundDeskProject.Track(
            id: UUID(), name: "Group", kind: "group", color: nil, muted: false, soloed: false,
            gainDb: 0, pan: 0, clips: [], groupId: nil, groupCollapsed: true, beat: nil
        )
        let selected = Set([tracks[0].id, tracks[2].id])
        let original = tracks + [group]
        let projected = SoundDeskProject.Track.moving(selected, to: original.count, parent: group.id, in: original)!
        let rows = project.visibleRows(collapsed: [], in: projected)
        precondition(rows.map(\.id.track) == [tracks[1].id, tracks[3].id, group.id, tracks[0].id, tracks[2].id])
        precondition(rows.map(\.depth) == [0, 0, 0, 1, 1])
        precondition(rows[3].clips == tracks[0].clips && rows[4].clips == tracks[2].clips)
        precondition(original.map(\.groupId).allSatisfy { $0 == nil })
        precondition(SoundDeskProject.Track.moving([group.id], to: projected.count, parent: group.id,
                                                  in: projected) == nil)
    }

    private static func checkPlayheadFollow() {
        var follow = TimelinePlayheadFollow()
        func advance(_ position: UInt64, offset: Double = 0, viewport: Double = 1_000,
                     playing: Bool = true, canScroll: Bool = true) -> Double? {
            follow.offset(frame: position, x: Double(position), offset: offset, viewport: viewport,
                          contentWidth: 2_000, playing: playing, canScroll: canScroll, looping: true)
        }

        precondition(advance(900) == nil)
        precondition(advance(925) == 21)
        precondition(advance(950, offset: 21) == 46)
        precondition(advance(950, offset: 46) == nil)
        precondition(advance(980, offset: 46, canScroll: false) == nil)
        follow.suspend()
        precondition(advance(1_000) == nil)
        precondition(advance(1_020, offset: 300) == nil)
        precondition(advance(1_220, offset: 300) == 316)
        precondition(advance(200, offset: 316) == 104)
        precondition(advance(2_000, offset: 104, playing: false) == nil)
        precondition(advance(2_000) == 1_000)
        precondition(advance(930, viewport: 400, playing: false) == nil)
        precondition(advance(930, viewport: 400) == 610)
    }
}
