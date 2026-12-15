import SwiftUI

struct TimelineEditorReveal: Equatable {
    let clip: UUID
    private let request = UUID()

    init?(clip: UUID, previousTrack: TimelineProject.Track?, track: TimelineProject.Track?) {
        if previousTrack?.kind == "midi", track?.kind == "midi", previousTrack?.id != track?.id { return nil }
        self.clip = clip
    }
}

struct TimelineEditorClipControls {
    typealias Clip = TimelineProject.Clip

    struct Preview {
        let clips: [Clip]
        let midiPatterns: [UUID: TimelineProject.Asset.MIDI]
    }

    @Binding var active: Bool
    let cancellation: Int
    let selection: TimelineClipMarquee.Selection
    let select: (TimelineClipMarquee.Selection) -> Void
    let moveSources: (Set<UUID>, UUID) -> [TimelineClipPlacement.MoveSource]
    let preview: (TimelineClipPlacement?) -> Preview?
    let commit: (TimelineClipPlacement) -> Void
    var trimBounds: (UUID, Bool) -> ClosedRange<UInt64>? = { _, _ in nil }
    var loopBounds: ([UUID], Bool) -> ClosedRange<UInt64>? = { _, _ in nil }
    var createPattern: (CGFloat, Double, Bool) -> Bool = { _, _, _ in false }
}

struct TimelineEditorClipEdgeDrag {
    typealias Edge = TimelineClipPlacement.Edge

    let clip: TimelineProject.Clip
    let clips: [UUID]
    let kind: Edge.Kind
    let left: Bool
    let geometry: TimelineClipSnapGeometry
    let initialOffset: CGFloat
    var edgeBounds: ClosedRange<UInt64>?
    var bodyHeight: CGFloat = 1
    var translation: CGSize = .zero

    func edit(offset: CGFloat, free: Bool, stretch: Bool) -> (request: Edge, target: Double?) {
        let distance = translation.width + offset - initialOffset
        let kind: Edge.Kind = stretch && !kind.isFade ? .stretch : kind
        let limits = kind == self.kind ? edgeBounds : nil
        let delta = geometry.editEdge(distance, clip: clip, left: left, kind: kind, free: free, limits: limits)
        let request = Edge(kind: kind, primary: clip.id, clips: clips, left: left, delta: delta.frames,
                           levelDelta: kind == .fadeShape ? -translation.height / max(1, bodyHeight) : 0)
        return (request, delta.target)
    }
}

@MainActor
struct TimelineEditorClipGestures {
    typealias Clip = TimelineProject.Clip

    private struct Move {
        let sources: [TimelineClipPlacement.MoveSource]
        let offset: CGFloat
        let geometry: TimelineClipSnapGeometry
        var translation: CGFloat = 0
    }

    private struct Marquee {
        let selection: TimelineClipMarquee
        let size: CGSize
        let pointsPerFrame: Double
        var pointer: CGPoint
    }

    private var move: Move?
    private var marquee: Marquee?
    private var moveSnap = TimelineSnapFeedback<Double>()
    private(set) var request: TimelineClipPlacement?
    private(set) var preview: TimelineEditorClipControls.Preview?
    private(set) var rectangle: CGRect?

    var movingClip: UUID? { move?.sources.first?.clip.id }
    var selecting: Bool { marquee != nil }

    mutating func beginMove(_ id: UUID, at offset: CGFloat, geometry: TimelineClipSnapGeometry,
                            extending: Bool, controls: TimelineEditorClipControls) -> Bool {
        guard !controls.active else { return false }
        let previous = controls.selection.ids
        let ids = previous.contains(id) || extending ? previous.union([id]) : [id]
        let sources = controls.moveSources(ids, id)
        guard !sources.isEmpty else { return false }
        move = Move(sources: sources, offset: offset, geometry: geometry)
        controls.active = true
        controls.select(.init(ids: ids, primary: id))
        return true
    }

    mutating func updateMove(translation: CGFloat? = nil, offset: CGFloat, free: Bool, copy: Bool,
                             controls: TimelineEditorClipControls) {
        if let translation { move?.translation = translation }
        guard let edit = movePlacement(offset: offset, free: free, copy: copy) else { return }
        updatePreview(edit.placement, controls: controls)
        moveSnap.update(preview != nil || edit.placement == nil ? edit.snap?.frame : nil)
    }

    mutating func finishMove(translation: CGFloat, offset: CGFloat, free: Bool, copy: Bool,
                             controls: TimelineEditorClipControls) {
        updateMove(translation: translation, offset: offset, free: free, copy: copy, controls: controls)
        let placement = request
        end(controls)
        if let placement { controls.commit(placement) }
    }

    private func movePlacement(offset: CGFloat, free: Bool, copy: Bool)
        -> (placement: TimelineClipPlacement?, snap: TimelineClipSnapGeometry.Snap?)? {
        guard let move else { return nil }
        return TimelineClipPlacement.moveWithinTracks(move.sources, translation: move.translation + offset - move.offset,
                                                      geometry: move.geometry, free: free, copy: copy)
    }

    static func emptyPoint(_ point: CGPoint, offset: CGFloat, pointsPerFrame: Double, clips: [Clip]) -> CGPoint? {
        let content = CGPoint(x: point.x + offset, y: point.y)
        guard !clips.contains(where: {
            (Double($0.startFrame) * pointsPerFrame..<Double($0.endFrame) * pointsPerFrame).contains(content.x)
        }) else { return nil }
        return content
    }

    mutating func beginMarquee(at point: CGPoint, offset: CGFloat, size: CGSize, pointsPerFrame: Double,
                               clips: [Clip], toggles: Bool, controls: TimelineEditorClipControls) -> Bool {
        guard !controls.active, CGRect(origin: .zero, size: size).contains(point),
              let origin = Self.emptyPoint(point, offset: offset, pointsPerFrame: pointsPerFrame, clips: clips)
        else { return false }
        marquee = .init(selection: .init(origin: origin, previous: controls.selection, toggles: toggles),
                         size: size, pointsPerFrame: pointsPerFrame, pointer: point)
        controls.active = true
        return true
    }

    mutating func updateMarquee(to pointer: CGPoint? = nil, offset: CGFloat, clips: [Clip], controls: TimelineEditorClipControls) {
        if let pointer { marquee?.pointer = pointer }
        guard let marquee else { return }
        let viewport = CGRect(x: offset, y: 0, width: marquee.size.width, height: marquee.size.height)
        let point = CGPoint(x: marquee.pointer.x + offset, y: marquee.pointer.y)
        let rect = marquee.selection.rectangle(to: point, in: viewport)
        rectangle = rect.isNull ? nil : rect
        let hits = clips.compactMap { clip -> UUID? in
            let bounds = CGRect(x: Double(clip.startFrame) * marquee.pointsPerFrame, y: 0,
                                width: Double(clip.lengthFrames) * marquee.pointsPerFrame, height: marquee.size.height)
            return rect.intersects(bounds) ? clip.id : nil
        }
        let selection = marquee.selection.selection(hitting: hits)
        if selection != controls.selection { controls.select(selection) }
    }

    mutating func updatePreview(_ placement: TimelineClipPlacement?, controls: TimelineEditorClipControls) {
        guard request != placement else { return }
        request = placement
        preview = controls.preview(placement)
    }

    mutating func end(_ controls: TimelineEditorClipControls, restoreSelection: Bool = false) {
        if restoreSelection, let marquee { controls.select(marquee.selection.previous) }
        updatePreview(nil, controls: controls)
        move = nil
        marquee = nil
        rectangle = nil
        moveSnap.reset()
        controls.active = false
    }
}
