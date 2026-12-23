import Foundation

enum MIDINoteDragMode {
    case move, leading, trailing

    init(x: CGFloat, width: CGFloat) {
        let edge = min(6, width / 3)
        if x <= edge { self = .leading }
        else if x >= width - edge { self = .trailing }
        else { self = .move }
    }

    func copiesNotes(option: Bool) -> Bool { self == .move && option }
}

struct MIDINoteDraw {
    private let id = UUID()
    let bounds: Range<Int>
    let anchorTick: Int
    let subdivision: Int
    let pitch: UInt8
    let velocity: UInt8

    init?(bounds: Range<Int>, anchorTick: Int, subdivision: Int, pitch: UInt8, velocity: UInt8) {
        guard !bounds.isEmpty else { return nil }
        self.bounds = bounds
        self.anchorTick = min(bounds.upperBound - 1, max(bounds.lowerBound, anchorTick))
        self.subdivision = subdivision
        self.pitch = pitch
        self.velocity = velocity
    }

    func note(endingAt tick: Int?) -> SoundDeskProject.Asset.MIDI.Note {
        let start = max(bounds.lowerBound, min(anchorTick, tick ?? anchorTick))
        let end = min(bounds.upperBound, max(start + 1, tick.map { max(anchorTick, $0) } ?? anchorTick + subdivision))
        return .init(id: id, startTick: UInt32(start), lengthTicks: UInt32(end - start),
                     pitch: pitch, velocity: velocity)
    }
}

struct MIDIGapDraw {
    struct Preview {
        let start: UInt64
        let end: UInt64
        let note: SoundDeskProject.Asset.MIDI.Note
        let snap: Double?
    }

    private let id = UUID()
    private let clock: ProjectClock
    private let gap: ClosedRange<Double>
    private let anchor: Double
    private let anchorSnap: Double?
    private let subdivision: Double
    private let pitch: UInt8
    private let velocity: UInt8

    init?(frame: Double, clips: [SoundDeskProject.Clip], clock: ProjectClock, scale: Double,
          bypass: Bool, pitch: UInt8, velocity: UInt8 = UInt8(SoundDeskDefaults.shared.midiDrawVelocity)) {
        var lower = 0.0
        var upper = Double(UInt64.max).nextDown
        for clip in clips {
            if Double(clip.endFrame) <= frame { lower = max(lower, Double(clip.endFrame)) }
            else if Double(clip.startFrame) > frame { upper = min(upper, Double(clip.startFrame)) }
            else { return nil }
        }
        guard lower <= upper, (lower...upper).contains(frame) else { return nil }
        let lastStart = min(upper - 1, clock.frame(from: upper, referenceOffset: -clock.referenceFrame(tick: 1)))
        guard lower <= lastStart else { return nil }
        let start = clock.snappedGridFrame(frame, within: lower...lastStart, scale: scale, bypass: bypass)
        let oneTick = clock.referenceFrame(tick: 1)
        let adjusted = clock.frame(from: start.frame, referenceOffset: oneTick) > upper
            ? max(lower, start.frame - 1) : start.frame
        let end = clock.frame(from: adjusted, referenceOffset: oneTick)
        guard end > adjusted, end <= upper else { return nil }
        self.clock = clock
        gap = lower...upper
        anchor = adjusted
        anchorSnap = adjusted == start.frame ? start.target : nil
        subdivision = max(1, (clock.gridSubdivisionQuarters(at: anchor, scale: scale)
                              * Double(ProjectClock.ticksPerQuarter)).rounded())
        self.pitch = pitch
        self.velocity = velocity
    }

    func preview(endingAt frame: Double?, scale: Double, bypass: Bool) -> Preview? {
        let target = frame.map { clock.snappedGridFrame($0, within: gap, scale: scale, bypass: bypass) }
        let start = min(anchor, target?.frame ?? anchor)
        let requested = target.map {
            clock.referenceTick(frame: clock.referenceOffset(from: start, to: max(anchor, $0.frame))).rounded()
        } ?? subdivision
        let available = clock.referenceTick(frame: clock.referenceOffset(from: start, to: gap.upperBound)).rounded(.up)
        var length = min(Double(UInt32.max), max(1, requested), available)
        var end = clock.frame(from: start, referenceOffset: clock.referenceFrame(tick: length))
        if end > gap.upperBound {
            length -= 1
            end = clock.frame(from: start, referenceOffset: clock.referenceFrame(tick: length))
        }
        guard length >= 1, end > start, end <= gap.upperBound,
              let first = UInt64(exactly: start), let last = UInt64(exactly: end) else { return nil }
        return .init(start: first, end: last, note: .init(id: id, startTick: 0, lengthTicks: UInt32(length),
                                                           pitch: pitch, velocity: velocity),
                     snap: target == nil && !bypass ? anchorSnap : target?.target)
    }
}

/// Keep enough columns ahead of the viewport to scroll between layout updates.
struct BeatHorizontalWindow: Equatable {
    static let pageWidth = 128.0
    let offset: Double

    init(offset: Double) {
        self.offset = floor(max(0, offset) / Self.pageWidth) * Self.pageWidth
    }

    func points(viewport: Double) -> Range<Double> {
        max(0, offset - Self.pageWidth)..<(offset + viewport + 2 * Self.pageWidth)
    }

    func columns(viewport: Double, stepWidth: Double, count: Int) -> Range<Int> {
        let visible = points(viewport: viewport)
        let first = Int(min(Double(count), floor(visible.lowerBound / stepWidth)))
        let last = Int(min(Double(count), ceil(visible.upperBound / stepWidth)))
        return first..<last
    }
}

struct BeatStepID: Hashable {
    let subtrack: UUID
    let tick: UInt32
}

extension Dictionary where Key == BeatStepID, Value == UInt8 {
    mutating func apply(_ changes: some Sequence<TimelineClipPlacement.EditorEdit.Step>) {
        for change in changes {
            self[Key(subtrack: change.id, tick: change.tick)] = change.velocity
        }
    }
}

struct ClipPatternTime {
    let clip: SoundDeskProject.Clip
    let clock: ProjectClock

    private var framesPerTick: Double {
        let stretch = clip.stretch.map { Double($0.outputFrames) / Double($0.sourceFrames) } ?? 1
        return max(Double.leastNormalMagnitude, clock.referenceFrame(tick: 960) / 960 * stretch)
    }

    var phase: Double { Double(clip.repeat?.phaseFrame ?? 0) }
    private var origin: Double { Double(clip.sourceOffsetFrame ?? 0) + phase }

    func ticks(forReferenceFrames frames: UInt64) -> Double {
        Double(frames) / framesPerTick
    }

    func frame(_ tick: Double) -> Double {
        clock.frame(from: Double(clip.startFrame), referenceOffset: tick * framesPerTick - origin)
    }

    func tick(_ frame: Double) -> Double {
        (clock.referenceOffset(from: Double(clip.startFrame), to: frame) + origin) / framesPerTick
    }

    func snappedNoteTick(at position: Double, within bounds: ClosedRange<Int>, scale: Double, bypass: Bool)
        -> (tick: Int, target: Double?) {
        let frames = frame(Double(bounds.lowerBound))...frame(Double(bounds.upperBound))
        let snapped = clock.snappedGridFrame(position, within: frames, scale: scale, bypass: bypass)
        let source = Int(tick(snapped.frame).rounded())
        return (min(bounds.upperBound, max(bounds.lowerBound, source)), snapped.target)
    }

    func visibleSubdivisionTicks(at tick: Int, scale: Double) -> Int {
        let quarters = clock.gridSubdivisionQuarters(at: frame(Double(tick)), scale: scale)
        let frames = clock.referenceFrame(tick: quarters * Double(ProjectClock.ticksPerQuarter))
        return max(1, Int((frames / framesPerTick).rounded()))
    }

    var firstSpan: ClosedRange<Double> {
        let start = Double(clip.startFrame)
        let end = Double(clip.endFrame)
        if clip.repeat != nil {
            let boundary = clock.frame(from: start, referenceOffset: Double(clip.firstCycleFrames))
            return start...max(start, min(end, boundary))
        }
        return start...end
    }

    func editableNotes(_ notes: [SoundDeskProject.Asset.MIDI.Note]) -> [SoundDeskProject.Asset.MIDI.Note] {
        let span = firstSpan
        let start = tick(span.lowerBound)
        let end = tick(span.upperBound)
        guard start < end else { return [] }
        return notes.filter {
            $0.lengthTicks > 0 && Double($0.startTick) < end
                && Double($0.startTick) + Double($0.lengthTicks) > start
        }
    }

}

/// A beat editor clock starts at the clip's visible left edge. Source ticks
/// identify edits even when cells are clipped by a trim or split by a repeat.
struct BeatEditorGrid {
    struct Cell: Identifiable {
        let tick: Int
        let span: Range<Double>
        let ghost: Bool

        var id: Double { span.lowerBound }
    }

    let clip: SoundDeskProject.Clip
    let clock: ProjectClock
    let stepTicks: Int
    let count: Int

    private var start: Double { Double(clip.startFrame) }
    private var referenceLength: Double { max(0, clock.referenceOffset(from: start, to: Double(clip.endFrame))) }
    private var stretch: Double {
        clip.stretch.map { Double($0.outputFrames) / Double($0.sourceFrames) } ?? 1
    }
    var displayFramesPerTick: Double {
        max(Double.leastNormalMagnitude, clock.referenceFrame(tick: 960) / 960 * (clip.repeat == nil ? stretch : 1))
    }
    var length: Double { referenceLength / displayFramesPerTick }

    func tick(at frame: Double) -> Double { clock.referenceOffset(from: start, to: frame) / displayFramesPerTick }

    func frame(at tick: Double) -> Double {
        clock.frame(from: start, referenceOffset: tick * displayFramesPerTick)
    }

    func cells(visible: Range<Double>, scale: Double) -> [Cell] {
        let length = referenceLength
        let period = clip.repeat.map { Double($0.lengthFrames) } ?? max(1, length)
        let phase = Double(clip.repeat?.phaseFrame ?? 0)
        let offset = Double(clip.sourceOffsetFrame ?? 0)
        let low = max(0, visible.lowerBound * displayFramesPerTick)
        let high = min(length, visible.upperBound * displayFramesPerTick)
        guard low < high, period > 0, count > 0, scale > 0 else { return [] }
        let firstFull = phase > 0 && length >= 2 * period - phase ? 1.0 : 0
        let stride = max(1, ceil(0.5 * displayFramesPerTick / (period * scale)))
        let last = ceil((high + phase) / period) - 1
        var pass = floor((low + phase) / period)
        var result: [Cell] = []

        func boundary(_ index: Int) -> Double {
            (clock.referenceFrame(tick: Double(index * stepTicks)) * stretch).rounded()
        }
        func partition(_ precedes: (Int) -> Bool) -> Int {
            var left = 0
            var right = count
            while left < right {
                let middle = (left + right) / 2
                if precedes(middle) { left = middle + 1 }
                else { right = middle }
            }
            return left
        }
        while pass <= last {
            let origin = pass * period - phase
            let start = max(0, origin)
            let end = min(length, origin + period)
            let first = partition { boundary($0 + 1) <= max(start, low) - origin + offset }
            let last = partition { boundary($0) < min(end, high) - origin + offset }
            for index in first..<max(first, last) {
                let sourceEnd = boundary(index + 1)
                let left = max(start, origin + boundary(index) - offset) / displayFramesPerTick
                let right = min(end, origin + sourceEnd - offset) / displayFramesPerTick
                if left < right {
                    let ghost = pass != firstFull && !(firstFull == 0 && pass == 1 && sourceEnd <= offset + phase)
                    result.append(.init(tick: index * stepTicks, span: left..<right, ghost: ghost))
                }
            }
            let next = pass + (pass < 2 ? 1 : stride)
            guard next > pass else { break }
            pass = next
        }
        return result
    }
}

struct ClipPattern: Sendable {
    struct Note: Sendable {
        let start: Int
        let end: Int
        let row: Int
    }

    struct Mark {
        let startFrame: Double
        let endFrame: Double
        let rowFraction: Double
        let row: Int
    }

    private struct Bin: Hashable {
        let row: Int
        let index: Int
    }

    private let levels: [[Note]]
    private let minimumRow: Int
    private let maximumRow: Int
    private let beatStep: Int?

    init(midi: SoundDeskProject.Asset.MIDI) {
        let notes = midi.notes.compactMap { note -> Note? in
            guard note.lengthTicks > 0, note.pitch < 128 else { return nil }
            return Note(start: Int(note.startTick), end: Int(note.startTick) + Int(note.lengthTicks), row: Int(note.pitch))
        }
        minimumRow = notes.map(\.row).min() ?? 60
        maximumRow = max(notes.map(\.row).max() ?? 72, minimumRow + 12)
        levels = [notes]
        beatStep = nil
    }

    init(beat: SoundDeskProject.Asset.BeatPattern.Pattern, rows: [UUID]) {
        let step = beat.resolution.ticks
        let length = Int(beat.bars) * 4 * ProjectClock.ticksPerQuarter
        let indices = Dictionary(uniqueKeysWithValues: rows.enumerated().map { ($0.element, $0.offset) })
        var notes = beat.steps.compactMap { hit -> Note? in
            let tick = Int(hit.startTick)
            guard tick < length, tick.isMultiple(of: step), let row = indices[hit.subtrackId] else { return nil }
            return Note(start: tick, end: tick + step, row: row)
        }
        // Match the egui beat overview down to one point per displayed bin.
        var bin = step
        var levels = [notes]
        while bin < length {
            bin *= 2
            var bins: [Bin: Note] = [:]
            for note in notes {
                let key = Bin(row: note.row, index: note.start / bin)
                if let other = bins[key] {
                    bins[key] = Note(start: min(note.start, other.start), end: max(note.end, other.end), row: note.row)
                } else {
                    bins[key] = note
                }
            }
            notes = bins.values.sorted { ($0.start, $0.row) < ($1.start, $1.row) }
            levels.append(notes)
        }
        self.levels = levels
        minimumRow = 0
        maximumRow = max(12, rows.count - 1)
        beatStep = step
    }

    func marks(clip: SoundDeskProject.Clip, clock: ProjectClock, visible: Range<Double>, framesPerPoint: Double) -> [Mark] {
        let clipStart = Double(clip.startFrame)
        let referenceLength = clock.referenceOffset(from: clipStart, to: Double(clip.endFrame))
        guard referenceLength > 0 else { return [] }
        let sourceStart = Double(clip.sourceOffsetFrame ?? 0)
        let repeatLength = clip.repeat.map { Double($0.lengthFrames) }
        let phase = Double(clip.repeat?.phaseFrame ?? 0)
        let stretch = clip.stretch.map { Double($0.outputFrames) / Double($0.sourceFrames) } ?? 1
        guard stretch.isFinite, stretch > 0, repeatLength.map({ $0 > 0 && phase < $0 }) ?? true else { return [] }

        let sourceFrame = { (tick: Int) in
            (clock.referenceFrame(tick: Double(tick)) * stretch).rounded()
        }
        let visibleStart = max(0, clock.referenceOffset(from: clipStart, to: visible.lowerBound))
        let visibleEnd = min(referenceLength, clock.referenceOffset(from: clipStart, to: visible.upperBound))
        // Use the source span represented by the viewport to bound repeats even across tempo changes.
        let referenceFramesPerPoint = max(1, (visibleEnd - visibleStart) / max(1, (visible.upperBound - visible.lowerBound) / framesPerPoint))

        var level = 0
        if let beatStep {
            var points = sourceFrame(beatStep) / referenceFramesPerPoint
            while points < 1 && level + 1 < levels.count {
                points *= 2
                level += 1
            }
        }
        let notes = levels[level]
        let base = repeatLength ?? referenceLength
        let first = repeatLength == nil ? 0 : floor(visibleStart / base)
        let last = repeatLength == nil ? 0 : floor(visibleEnd / base) + 1
        let stride = max(1, ceil(0.5 * referenceFramesPerPoint / base))
        guard first.isFinite, last.isFinite, stride.isFinite, first + stride > first else { return [] }

        var result: [Mark] = []
        var cycle = first
        while cycle <= last {
            let origin = sourceStart + phase - cycle * base
            for note in notes {
                let croppedStart = max(sourceFrame(note.start), sourceStart)
                let croppedEnd = min(sourceFrame(note.end), repeatLength.map { sourceStart + $0 } ?? .infinity)
                guard croppedEnd > croppedStart else { continue }
                let left = max(0, croppedStart - origin)
                let right = min(referenceLength, croppedEnd - origin)
                guard right > left, right >= visibleStart, left <= visibleEnd else { continue }
                let startFrame = clock.frame(from: clipStart, referenceOffset: left)
                let endFrame = clock.frame(from: clipStart, referenceOffset: right)
                guard endFrame >= visible.lowerBound, startFrame <= visible.upperBound else { continue }
                result.append(Mark(
                    startFrame: startFrame, endFrame: endFrame,
                    rowFraction: Double(note.row - minimumRow + 1) / Double(maximumRow - minimumRow + 2),
                    row: note.row
                ))
            }
            cycle += stride
        }
        return result
    }
}
