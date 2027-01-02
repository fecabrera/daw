import Foundation
import Observation

struct TimelineClipSnapGeometry {
    struct Snap {
        let delta: Double
        let frame: Double
    }

    let clock: ProjectClock
    let scale: Double
    let sampleRate: UInt32

    func patternStart(at x: CGFloat, clips: [SoundDeskProject.Clip], snapClips: [SoundDeskProject.Clip], free: Bool)
        -> (frame: UInt64, target: Double?)? {
        guard scale.isFinite, scale > 0 else { return nil }
        let position = Double(x) * Double(sampleRate) / scale
        guard position.isFinite, position >= 0, position < Double(UInt64.max),
              !clips.contains(where: { (Double($0.startFrame)..<Double($0.endFrame)).contains(position) }) else { return nil }
        let raw = clock.boundedFrame(position, within: 0...UInt64.max, scale: scale, snap: false)
        guard !free else { return (raw, nil) }
        let anchors = snapClips.flatMap { clip in
            let boundaries = clip.repeat.map { cycle in
                Self.repeatBoundaries(near: Double(raw), fixed: clip.startFrame, length: cycle.lengthFrames)
                    .compactMap(UInt64.init(exactly:)).filter { (clip.startFrame...clip.endFrame).contains($0) }
            } ?? []
            return [clip.startFrame, clip.endFrame] + boundaries
        }
        let target = delta(0, minimum: -Double(raw), maximum: Double(UInt64.max - raw),
                           edges: [([raw], anchors)])?.frame
        return (target.map { clock.boundedFrame($0, within: 0...UInt64.max, scale: scale, snap: false) } ?? raw, target)
    }

    func groupDelta(_ translation: Double, clips: [SoundDeskProject.Clip], free: Bool,
                    edges: [(frames: [UInt64], anchors: [UInt64])]) -> (frames: Double, snap: Snap?) {
        let raw = (translation * Double(sampleRate) / scale).rounded()
        let minimum = -Double(clips.map(\.startFrame).min() ?? 0)
        let maximum = Double(clips.map { UInt64.max - $0.endFrame }.min() ?? 0)
        let bounded = min(maximum, max(minimum, raw))
        let snap = free || raw != bounded || raw == 0 ? nil
            : delta(bounded, minimum: minimum, maximum: maximum, edges: edges)
        return (snap?.delta ?? bounded, snap)
    }

    func editEdge(_ translation: Double, clip: SoundDeskProject.Clip, left: Bool,
                  kind: TimelineClipPlacement.Edge.Kind, free: Bool,
                  limits: ClosedRange<UInt64>?) -> (frames: Int64, target: Double?) {
        let edge = left ? clip.startFrame : clip.endFrame
        if kind == .repeat {
            let fixed = left ? clip.endFrame : clip.startFrame
            let length = clip.repeat?.lengthFrames ?? clip.lengthFrames
            let anchors = [clip.startFrame, clip.endFrame]
                + (limits.map { [$0.lowerBound, $0.upperBound] } ?? [])
            return edgeDelta(translation, from: edge, snap: !free, limits: limits, anchors: anchors,
                             repeatCycle: (fixed, length))
        }
        let anchors = kind == .trim && limits == nil ? [clip.startFrame, clip.endFrame] : []
        return edgeDelta(translation, from: edge, snap: !free && !kind.isFade, limits: limits, anchors: anchors)
    }

    func edgeDelta(_ translation: Double, from edge: UInt64, snap: Bool,
                   limits: ClosedRange<UInt64>? = nil, anchors: [UInt64] = [],
                   repeatCycle: (fixed: UInt64, length: UInt64)? = nil) -> (frames: Int64, target: Double?) {
        let offset = (translation * Double(sampleRate) / scale).rounded()
        let origin = Double(edge)
        let position = origin + offset
        let bounds = limits.map { Double($0.lowerBound)...Double($0.upperBound) } ?? 0...Double(UInt64.max)
        let bounded = limits == nil ? position : min(bounds.upperBound, max(bounds.lowerBound, position))
        var hit: Snap?
        if snap, offset != 0, bounded == position, bounds.contains(position) {
            if let cycle = repeatCycle {
                let radius = 6 * Double(sampleRate) / scale
                let target = Self.repeatBoundaries(near: position, fixed: cycle.fixed, length: cycle.length)
                    .filter { bounds.contains($0) && abs($0 - position) <= radius }
                    .min { abs($0 - position) < abs($1 - position) }
                hit = target.map { Snap(delta: $0 - origin, frame: $0) }
            }
            hit = hit ?? delta(offset, minimum: bounds.lowerBound - origin, maximum: bounds.upperBound - origin,
                               edges: [(frames: [edge], anchors: anchors)])
        }
        let displacement = hit?.delta ?? bounded - origin
        return (Int64(max(Double(Int64.min), min(Double(Int64.max).nextDown, displacement))), hit?.frame)
    }

    private static func repeatBoundaries(near position: Double, fixed: UInt64, length: UInt64) -> [Double] {
        let origin = Double(fixed)
        let step = Double(max(1, length))
        let previous = origin + floor((position - origin) / step) * step
        return [previous, previous + step]
    }

    func delta(_ delta: Double, minimum: Double, maximum: Double,
               edges: [(frames: [UInt64], anchors: [UInt64])]) -> Snap? {
        let radius = 6 * Double(sampleRate) / scale
        var grid: (target: ProjectClock.GridTarget, snap: Snap)?
        var boundary: (distance: Double, snap: Snap)?
        for pair in edges {
            for frame in pair.frames {
                let origin = Double(frame)
                let raw = origin + delta
                let lower = max(0, origin + minimum)
                let upper = min(Double(UInt64.max), origin + maximum)
                guard lower <= raw, raw <= upper else { continue }
                if let target = clock.gridTarget(near: raw, within: lower...upper, scale: scale) {
                    let rank = (target.priority, target.distance)
                    if grid.map({ rank < ($0.target.priority, $0.target.distance) }) ?? true {
                        grid = (target, Snap(delta: target.frame - origin, frame: target.frame))
                    }
                }
                for anchor in pair.anchors where (lower...upper).contains(Double(anchor)) {
                    let distance = abs(Double(anchor) - raw)
                    if distance <= radius, distance < (boundary?.distance ?? .infinity) {
                        boundary = (distance, Snap(delta: Double(anchor) - origin, frame: Double(anchor)))
                    }
                }
            }
        }
        return grid?.snap ?? boundary?.snap
    }
}

struct TimelineClipMarquee {
    struct Selection: Equatable {
        var ids: Set<UUID>
        var primary: UUID?
    }

    let origin: CGPoint
    let previous: Selection
    let toggles: Bool

    func rectangle(to point: CGPoint, in viewport: CGRect) -> CGRect {
        CGRect(x: min(origin.x, point.x), y: min(origin.y, point.y),
               width: max(1, abs(point.x - origin.x)), height: max(1, abs(point.y - origin.y))).intersection(viewport)
    }

    func selection(hitting hits: [UUID]) -> Selection {
        let targets = Set(hits)
        let ids = toggles ? previous.ids.symmetricDifference(targets) : targets
        return .init(ids: ids, primary: previous.primary.flatMap { ids.contains($0) ? $0 : nil }
                     ?? hits.first(where: ids.contains))
    }
}

/// Move the native clip host by whole pages, keeping the visible lane
/// inside it while SwiftUI reports a new scroll offset.
struct TimelineClipWindow: Equatable {
    let start: CGFloat
    let width: CGFloat

    init(offset: CGFloat, viewport: CGFloat) {
        let page = max(1, viewport.rounded(.up))
        start = max(0, (floor(offset / page) - 1) * page)
        width = 3 * page
    }
}

/// The same observation key survives press, drag, commit and Escape. A clip that
/// scrolls into view reads current membership without allocating a per-clip cache.
@MainActor
final class TimelineClipHighlights: Observable {
    private let changes = ObservationRegistrar()
    private var ids: Set<UUID> = []

    subscript(id: UUID) -> Bool {
        changes.access(self, keyPath: \Self[id])
        return ids.contains(id)
    }

    func display(_ selection: Set<UUID>) {
        let changed = ids.symmetricDifference(selection)
        for id in changed { changes.willSet(self, keyPath: \Self[id]) }
        ids = selection
        for id in changed { changes.didSet(self, keyPath: \Self[id]) }
    }
}

/// A Timeline gesture uses the displayed row order, including empty Beat subtrack slots.
/// Only the overlay observes pointer motion. Publish membership changes separately.
@MainActor @Observable
final class TimelineMarqueeDrag {
    typealias Selection = TimelineClipMarquee.Selection

    struct Layout {
        let rows: [SoundDeskProject.Row]
        let scale: Double
        let sampleRate: UInt32
        let rowHeight: CGFloat
        let viewport: CGSize

        func bounds(_ clip: SoundDeskProject.Clip, row: Int) -> CGRect {
            CGRect(x: Double(clip.startFrame) / Double(sampleRate) * scale, y: CGFloat(row) * rowHeight,
                   width: Double(clip.lengthFrames) / Double(sampleRate) * scale, height: rowHeight)
        }
    }

    @ObservationIgnored var layout: Layout
    let highlights: TimelineClipHighlights
    private(set) var selection: Selection
    // Editor focus changes less often than membership. Keep both reads synchronous.
    private(set) var primary: UUID?
    // Remember only views that actually mounted. Empty hits must not search
    // the project or turn a previous owner into an active edit target.
    struct Options: Equatable {
        let clip: SoundDeskProject.Clip
        let clips: [SoundDeskProject.Clip]
        let audio: [SoundDeskProject.Clip]
    }

    @ObservationIgnored var lastOptions: Options?
    @ObservationIgnored var lastAudioTrack: SoundDeskProject.Track?
    private(set) var rectangle: CGRect?
    private let marquee: TimelineClipMarquee

    init(layout: Layout, marquee: TimelineClipMarquee, highlights: TimelineClipHighlights) {
        self.highlights = highlights
        highlights.display(marquee.previous.ids)
        self.layout = layout
        self.marquee = marquee
        selection = marquee.previous
        primary = marquee.previous.primary
    }

    /// Timeline allows zero-width and zero-height rectangles. The lower editors use a one-point minimum.
    @discardableResult
    func update(to target: CGPoint, offset: CGPoint, firstSelected: (Set<UUID>) -> UUID?) -> Selection? {
        let origin = marquee.origin
        let rect = CGRect(x: min(origin.x, target.x), y: min(origin.y, target.y),
                          width: abs(target.x - origin.x), height: abs(target.y - origin.y))
            .intersection(CGRect(origin: offset, size: layout.viewport))
        rectangle = rect.isNull ? nil : rect
        var ids = marquee.toggles ? marquee.previous.ids : []
        var firstHit: UUID?
        if !rect.isNull {
            // Include both neighbours at exact row edges. CGRect decides the final intersection.
            let start = max(0, Int(ceil(rect.minY / layout.rowHeight)) - 1)
            let end = min(layout.rows.count, Int(floor(rect.maxY / layout.rowHeight)) + 1)
            if start < end {
                for row in start..<end {
                    for clip in layout.rows[row].clips where rect.intersects(layout.bounds(clip, row: row)) {
                        if firstHit == nil { firstHit = clip.id }
                        if !ids.insert(clip.id).inserted { ids.remove(clip.id) }
                    }
                }
            }
        }

        let primary: UUID?
        if ids.isEmpty {
            primary = nil
        } else if let saved = marquee.previous.primary, ids.contains(saved) {
            primary = saved
        } else if let current = selection.primary, ids.contains(current) {
            primary = current
        } else {
            primary = marquee.toggles ? firstSelected(ids) : firstHit
        }
        // Compare with the last delivery, even if SwiftUI has not yet drawn it.
        guard primary != selection.primary || ids != selection.ids else { return nil }
        highlights.display(ids)
        selection = .init(ids: ids, primary: primary)
        if self.primary != primary { self.primary = primary }
        return selection
    }
}

struct TimelineClipPlacement: Encodable, Equatable {
    struct Pending {
        let request: TimelineClipPlacement
        var tracks: [SoundDeskProject.Track]? = nil
        var patterns: [UUID: ClipPattern] = [:]

        func track(over original: SoundDeskProject.Track?, destination: UUID?) -> SoundDeskProject.Track? {
            guard let preview = tracks?.first(where: { $0.id == (destination ?? original?.id) }) else { return nil }
            guard var original, original.id == preview.id else { return preview }
            original.clips = preview.clips
            return original
        }
    }

    struct NewTrack: Encodable, Equatable {
        let id: UUID
        let kind: String
        var name: String?
        var instrumentFrom: UUID?
    }

    struct Move: Encodable, Equatable {
        let source: UUID
        let id: UUID
        let track: UUID
        let frame: UInt64
    }

    struct MoveSource {
        let clip: SoundDeskProject.Clip
        let track: UUID
        let neighbors: [SoundDeskProject.Clip]
        let copyID = UUID()
    }

    static func moveWithinTracks(_ sources: [MoveSource], translation: Double, geometry: TimelineClipSnapGeometry,
                                 free: Bool, copy: Bool) -> (placement: Self?, snap: TimelineClipSnapGeometry.Snap?) {
        let moving = copy ? Set<UUID>() : Set(sources.map(\.clip.id))
        let edges = sources.map { source in
            let anchors = source.neighbors.filter { !moving.contains($0.id) }.flatMap { [$0.startFrame, $0.endFrame] }
            return (frames: [source.clip.startFrame, source.clip.endFrame], anchors: anchors)
        }
        let delta = geometry.groupDelta(translation, clips: sources.map(\.clip), free: free, edges: edges)
        guard !sources.isEmpty, delta.frames != 0 else { return (nil, delta.snap) }
        let moves = sources.map { source in
            let frame = geometry.clock.boundedFrame(Double(source.clip.startFrame) + delta.frames,
                within: 0...(UInt64.max - source.clip.lengthFrames), scale: geometry.scale, snap: false)
            return Move(source: source.clip.id, id: copy ? source.copyID : source.clip.id, track: source.track, frame: frame)
        }
        return (.init(tracks: [], clips: moves), delta.snap)
    }

    struct Edge: Encodable, Equatable {
        enum Kind: String, Encodable {
            case trim, `repeat`, stretch, boundary, fadeDuration = "fade_duration", fadeShape = "fade_shape"

            var isFade: Bool { self == .fadeDuration || self == .fadeShape }
        }

        let kind: Kind
        let primary: UUID
        let clips: [UUID]
        let left: Bool
        let delta: Int64
        var levelDelta: Double = 0

        static func beatLength(of clip: SoundDeskProject.Clip, to length: UInt64) -> Self? {
            guard length != clip.lengthFrames else { return nil }
            let distance = max(length, clip.lengthFrames) - min(length, clip.lengthFrames)
            guard let magnitude = Int64(exactly: distance) else { return nil }
            return Self(kind: clip.repeat == nil ? .trim : .repeat, primary: clip.id, clips: [clip.id],
                        left: false, delta: length < clip.lengthFrames ? -magnitude : magnitude)
        }
    }

    struct Catalog: Encodable, Equatable {
        let kind: CatalogKind
        let entries: [String]
        let track: UUID?
        let newTrack: UUID?
        let frame: UInt64
    }

    struct FilePreview: Encodable, Equatable {
        let track: UUID?
        let newTrack: UUID
        let clip: UUID
        let asset: UUID
        let frame: UInt64
        let frames: UInt64
        let name: String
        let path: String
        let prepared: Bool

        func keepFragmentIDs(in preview: inout SoundDeskProject.Track, from original: SoundDeskProject.Track,
                             ids: inout [UUID: UUID]) {
            guard prepared else { return }
            let originalIDs = Set(original.clips.map(\.id))
            var split = original.clips.filter { $0.startFrame < frame && frame + frames < $0.endFrame }
            // Each preview edit generates a fresh ID for an uncovered right fragment.
            for index in preview.clips.indices {
                let piece = preview.clips[index]
                guard piece.id != clip, !originalIDs.contains(piece.id),
                      let match = split.firstIndex(where: { $0.assetId == piece.assetId && $0.endFrame == piece.endFrame })
                else { continue }
                let source = split.remove(at: match).id
                let stable = ids[source] ?? piece.id
                ids[source] = stable
                preview.clips[index].id = stable
            }
        }
    }

    struct RangeEdit: Encodable, Equatable {
        let sources: [UUID]
        let start: UInt64
        let end: UInt64
        var destinations: [UUID]?
        var destinationStart: UInt64?
        var copy = false
    }

    enum ClipboardSelection: Encodable, Equatable {
        case clips([UUID])
        case range(tracks: [UUID], start: UInt64, end: UInt64)

        private enum Field: CodingKey { case kind, clips, tracks, start, end }

        func encode(to encoder: Encoder) throws {
            var fields = encoder.container(keyedBy: Field.self)
            switch self {
            case .clips(let ids):
                try fields.encode("clips", forKey: .kind)
                try fields.encode(ids, forKey: .clips)
            case .range(let tracks, let start, let end):
                try fields.encode("range", forKey: .kind)
                try fields.encode(tracks, forKey: .tracks)
                try fields.encode(start, forKey: .start)
                try fields.encode(end, forKey: .end)
            }
        }
    }

    struct EditorEdit: Encodable, Equatable {
        enum Operation: String, Encodable {
            case batch
            case beatStep = "beat_step", beatSteps = "beat_steps", beatGrid = "beat_grid", audioGain = "audio_gain"
            case audioName = "audio_name", audioTranspose = "audio_transpose", audioChannels = "audio_channels"
            case audioFade = "audio_fade", audioFades = "audio_fades"
        }

        struct Step: Encodable, Equatable {
            let id: UUID
            let tick: UInt32
            let velocity: UInt8?
        }

        struct FadeChange: Encodable, Equatable {
            var crossfade: Bool?
            var durationDelta: Int64?
            var levelDelta: Double?
            var positionDelta: Double?
        }

        let operation: Operation
        let clip: UUID
        var id: UUID?
        var tick: UInt32?
        var velocity: UInt8?
        var bars: UInt8?
        var resolution: SoundDeskProject.Asset.BeatPattern.Resolution?
        var gainDb: Double?
        var steps: [Step]?
        var name: String?
        var transpose: Int?
        var channels: SoundDeskProject.Clip.Channels?
        var left: Bool?
        var fade: SoundDeskProject.Clip.Fade?
        var edits: [EditorEdit]?
        var clips: [UUID]?
        var fadeChange: FadeChange?

        var beatStepChanges: [Step]? {
            switch operation {
            case .beatStep:
                guard let id, let tick else { return nil }
                return [Step(id: id, tick: tick, velocity: velocity)]
            case .beatSteps: return steps
            default: return nil
            }
        }
    }

    struct MIDIChanges: Encodable, Equatable {
        let clip: UUID
        var remove: [UUID] = []
        var notes: [SoundDeskProject.Asset.MIDI.Note] = []
        var preserveOverlaps = false

        static func copySelection(in changes: [Self]) -> Set<MIDINoteID>? {
            guard !changes.isEmpty, changes.allSatisfy({ $0.remove.isEmpty && !$0.notes.isEmpty }) else { return nil }
            return Set(changes.flatMap { change in
                change.notes.map { MIDINoteID(clip: change.clip, note: $0.id) }
            })
        }
    }

    struct MIDIGap: Encodable, Equatable {
        let track: UUID
        let frame: UInt64
        let note: SoundDeskProject.Asset.MIDI.Note
    }

    struct MIDIVelocityEdit: Equatable {
        let reference: Int
        let range: ClosedRange<Int>
        private let groups: [MIDIChanges]

        init?(_ groups: [MIDIChanges]) {
            let velocities = groups.flatMap { $0.notes.map { Int($0.velocity) } }
            guard let reference = velocities.first, let minimum = velocities.min(), let maximum = velocities.max()
            else { return nil }
            self.reference = reference
            range = (reference + 1 - minimum)...(reference + 127 - maximum)
            self.groups = groups
        }

        func changes(to velocity: Int) -> [MIDIChanges] {
            let delta = min(range.upperBound, max(range.lowerBound, velocity)) - reference
            guard delta != 0 else { return [] }
            return groups.map { group in
                MIDIChanges(clip: group.clip, notes: group.notes.map { note in
                    .init(id: note.id, startTick: note.startTick, lengthTicks: note.lengthTicks,
                          pitch: note.pitch, velocity: UInt8(Int(note.velocity) + delta))
                }, preserveOverlaps: true)
            }
        }
    }

    let tracks: [NewTrack]
    let clips: [Move]
    var edge: Edge?
    var catalog: Catalog?
    var command: TimelineClipCommandRequest?
    var file: FilePreview?
    var range: RangeEdit?
    var editor: EditorEdit?
    var midiEdits: [MIDIChanges]?
    var midiGap: MIDIGap?
    var midiPitchGesture: UUID?
    var cut: ClipboardSelection?

    var selection: Set<UUID> {
        if let edge { return Set(edge.clips) }
        return Set(clips.map(\.id))
    }

    struct Reply: Decodable {
        let tracks: [SoundDeskProject.Track]?
        let trackOrder: [UUID]?
        let assets: [SoundDeskProject.Asset]?
        let error: String?
        let incoming: [UUID]?
        let destination: UUID?
        let clipboardToken: String?
    }
}

struct MIDINoteID: Hashable {
    let clip: UUID
    let note: UUID
}

#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
enum TimelineClipReleaseStage: Equatable {
    case preview(TimelineClipPlacement), release, finish
}
#endif

struct MIDIPitchPreview: Encodable, Equatable {
    struct Note: Encodable, Equatable {
        let clip: UUID
        let note: UUID
        let pitch: UInt8
    }

    let gesture: UUID
    let project: UUID
    let track: UUID
    let notes: [Note]
}


#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
enum MIDIVelocityFixture {
    static func addPattern(track: UUID) -> TimelineClipPlacement {
        .init(tracks: [], clips: [], command: .init(action: .addPattern, clips: [],
                                                    primary: nil, track: track, frame: 0))
    }

    static func notes(clip: UUID) -> TimelineClipPlacement {
        let values: [(UInt32, UInt8, UInt8)] = [(0, 60, 32), (240, 62, 64), (480, 64, 100),
                                               (480, 67, 78), (720, 65, 127)]
        let notes = values.map { tick, pitch, velocity in
            SoundDeskProject.Asset.MIDI.Note(id: UUID(), startTick: tick, lengthTicks: 220,
                                            pitch: pitch, velocity: velocity)
        }
        return .init(tracks: [], clips: [], midiEdits: [.init(clip: clip, notes: notes)])
    }
}
#endif
