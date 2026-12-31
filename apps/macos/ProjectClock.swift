import Foundation

/// Read-only projection of the project tempo and signature maps.
struct ProjectClock: Sendable {
    static let ticksPerQuarter = 960

    private struct Tempo: Sendable {
        let startFrame: UInt64
        var frame: Double { Double(startFrame) }
        let quarter: Double
        let bpm: Double
        var endBPM: Double
        var duration: Double = 0

        func bpm(at elapsed: Double) -> Double {
            guard duration > 0, elapsed > 0 else { return bpm }
            let fraction = min(1, elapsed / duration)
            return bpm * (1 - fraction) + endBPM * fraction
        }

        func quarters(at frame: Double, minute: Double) -> Double {
            let elapsed = frame - self.frame
            return quarter + elapsed * (bpm + bpm(at: elapsed)) * 0.5 / minute
        }

        func elapsed(at area: Double) -> Double {
            guard duration > 0, bpm != endBPM, area > 0 else { return area / bpm }
            let fraction = min(1, area / (duration * (bpm + endBPM) * 0.5))
            let current = sqrt(bpm * bpm * (1 - fraction) + endBPM * endBPM * fraction)
            return 2 * area / (bpm + current)
        }
    }

    private struct Meter: Sendable {
        let startFrame: UInt64
        var frame: Double { Double(startFrame) }
        let quarter: Double
        let bar: Double
        let signature: SoundDeskProject.Signature

        var beatQuarters: Double { 4 / Double(signature.denominator) }
        var beatsPerBar: Double { Double(signature.numerator) }
        var barQuarters: Double { beatQuarters * beatsPerBar }
    }

    struct Tick {
        let x: Double
        let frame: Double
        let beat: Double
        let isBar: Bool
        let isBeat: Bool
        var label: String?
    }

    struct GridTarget {
        let frame: Double
        let priority: Int
        let distance: Double
    }

    private let rate: Double
    private let referenceBPM: Double
    private let tempos: [Tempo]
    private let meters: [Meter]
    private let boundaries: [Double]

    init(rate: UInt32 = 48_000, bpm: Double = 120, signature: SoundDeskProject.Signature = .commonTime,
         timing: SoundDeskProject.Timing? = nil,
         signaturePreview: (frame: UInt64, value: SoundDeskProject.Signature)? = nil) {
        self.rate = Double(rate)
        referenceBPM = bpm
        let minute = 60 * Double(rate)
        let ramps = (timing?.version ?? 1) == 2
        var tempos = [Tempo(startFrame: 0, quarter: 0, bpm: bpm, endBPM: bpm)]
        for event in (timing?.tempos ?? []).dropFirst() {
            let frame = Double(event.startFrame)
            let index = tempos.count - 1
            tempos[index].duration = frame - tempos[index].frame
            if ramps { tempos[index].endBPM = event.bpm }
            let quarter = tempos[index].quarters(at: frame, minute: minute)
            tempos.append(Tempo(startFrame: event.startFrame, quarter: quarter, bpm: event.bpm, endBPM: event.bpm))
        }
        self.tempos = tempos
        let origin = signaturePreview?.frame == 0 ? signaturePreview?.value ?? signature : signature
        var meters = [Meter(startFrame: 0, quarter: 0, bar: 1, signature: origin)]
        var tempoIndex = 0
        for event in (timing?.signatures ?? []).dropFirst() {
            let frame = Double(event.startFrame)
            while tempoIndex + 1 < tempos.count, tempos[tempoIndex + 1].frame <= frame {
                tempoIndex += 1
            }
            let tempo = tempos[tempoIndex]
            let quarter = tempo.quarters(at: frame, minute: minute)
            let previous = meters[meters.count - 1]
            let bars = max(1, ceil((quarter - previous.quarter) / previous.barQuarters - 1e-10))
            let value = signaturePreview?.frame == event.startFrame
                ? signaturePreview?.value ?? event.signature : event.signature
            meters.append(Meter(startFrame: event.startFrame, quarter: quarter,
                                bar: previous.bar + bars, signature: value))
        }
        self.meters = meters
        boundaries = Set(tempos.map(\.frame) + meters.map(\.frame)).sorted()
    }

    var initialBeatSeconds: Double { 60 / referenceBPM * meters[0].beatQuarters }

    func timing(at frame: UInt64) -> (signature: SoundDeskProject.Signature, bpm: Double) {
        let frame = Double(frame)
        return (meter(at: frame).signature, bpm(at: frame))
    }

    func timingAnchor(at frame: UInt64, isTempo: Bool) -> UInt64 {
        isTempo
            ? tempos[Self.floorIndex(tempos) { $0.startFrame <= frame }].startFrame
            : meters[Self.floorIndex(meters) { $0.startFrame <= frame }].startFrame
    }

    func shifted(_ origin: UInt64, by steps: Double, bars: Bool) -> UInt64 {
        guard steps != 0 else { return origin }
        let position = Double(origin)
        let meter = meter(at: position)
        let quarters = steps * (bars ? meter.barQuarters : meter.beatQuarters)
        let destination = frame(at: max(0, quarter(at: position) + quarters)).rounded(.up)
        return destination >= Double(UInt64.max) ? UInt64.max : UInt64(destination)
    }

    func position(at frame: UInt64) -> (bar: Double, beat: Double) {
        let frame = Double(frame)
        let meter = meter(at: frame)
        let beats = floor(max(0, quarter(at: frame) - meter.quarter) / meter.beatQuarters + 1e-10)
        return (meter.bar + floor(beats / meter.beatsPerBar),
                beats.truncatingRemainder(dividingBy: meter.beatsPerBar) + 1)
    }

    func markerEnd(_ marker: SoundDeskProject.Marker) -> Double {
        let start = Double(marker.startFrame)
        if let length = marker.lengthFrames { return start + Double(length) }
        return frame(at: quarter(at: start) + meter(at: start).barQuarters).rounded()
    }

    func referenceFrame(tick: Double) -> Double {
        (tick * rate * 60 / (referenceBPM * Double(Self.ticksPerQuarter))).rounded()
    }

    func referenceTick(frame: Double) -> Double {
        frame * referenceBPM * Double(Self.ticksPerQuarter) / (rate * 60)
    }

    func referenceOffset(from start: Double, to end: Double) -> Double {
        ((quarter(at: end) - quarter(at: start)) * 60 * rate / referenceBPM).rounded()
    }

    func frame(from start: Double, referenceOffset: Double) -> Double {
        frame(at: quarter(at: start) + referenceOffset * referenceBPM / (60 * rate)).rounded()
    }

    func repeatBoundaries(for clip: SoundDeskProject.Clip, pattern: Bool,
                          visible: Range<Double>, framesPerPoint: Double) -> [Double] {
        guard let cycle = clip.repeat, cycle.lengthFrames > 0, framesPerPoint > 0 else { return [] }
        let clipStart = Double(clip.startFrame)
        let clipEnd = Double(clip.endFrame)
        let visibleStart = max(clipStart, visible.lowerBound)
        let visibleEnd = min(clipEnd, visible.upperBound)
        guard visibleEnd > visibleStart else { return [] }

        let length = Double(cycle.lengthFrames)
        let first = Double(clip.firstCycleFrames)
        let lower = pattern ? referenceOffset(from: clipStart, to: visibleStart) : visibleStart - clipStart
        let upper = pattern ? referenceOffset(from: clipStart, to: visibleEnd) : visibleEnd - clipStart
        let points = (visibleEnd - visibleStart) / framesPerPoint
        guard upper > lower, length * points >= 4 * (upper - lower) else { return [] }

        var boundary = first + max(0, ceil((lower - first) / length)) * length
        var result: [Double] = []
        while boundary <= upper {
            let position = pattern ? frame(from: clipStart, referenceOffset: boundary) : clipStart + boundary
            if position >= visibleStart, position < visibleEnd {
                result.append(position)
            }
            let next = boundary + length
            guard next > boundary else { break }
            boundary = next
        }
        return result
    }

    func quarter(at frame: Double) -> Double {
        tempo(at: frame).quarters(at: frame, minute: 60 * rate)
    }

    private func tempo(at frame: Double) -> Tempo {
        tempos[Self.floorIndex(tempos) { $0.frame <= frame }]
    }

    private func bpm(at frame: Double) -> Double {
        let tempo = tempo(at: frame)
        return tempo.bpm(at: frame - tempo.frame)
    }

    private func meter(at frame: Double) -> Meter {
        meters[Self.floorIndex(meters) { $0.frame <= frame }]
    }

    func frame(at quarter: Double) -> Double {
        let tempo = tempos[Self.floorIndex(tempos) { $0.quarter <= quarter }]
        return tempo.frame + tempo.elapsed(at: (quarter - tempo.quarter) * 60 * rate)
    }

    func boundedFrame(_ position: Double, within bounds: ClosedRange<UInt64>, scale: Double, snap: Bool) -> UInt64 {
        framePlacement(position, within: bounds, scale: scale, snap: snap).frame
    }

    func framePlacement(_ position: Double, within bounds: ClosedRange<UInt64>, scale: Double, snap: Bool)
        -> (frame: UInt64, target: UInt64?) {
        let rounded = position.rounded()
        if rounded <= Double(bounds.lowerBound) { return (bounds.lowerBound, nil) }
        if rounded >= Double(bounds.upperBound) { return (bounds.upperBound, nil) }
        let raw = UInt64(rounded)
        let target = snap ? nearestGridFrame(to: raw, within: bounds, scale: scale) : nil
        return (target ?? raw, target)
    }

    func nearestGridFrame(to frame: UInt64, within bounds: ClosedRange<UInt64>, scale: Double) -> UInt64? {
        guard bounds.contains(frame), scale.isFinite, scale > 0 else { return nil }
        let pointsPerFrame = scale / rate
        let x = Double(frame) * pointsPerFrame
        let lower = Double(bounds.lowerBound) * pointsPerFrame
        let upper = Double(bounds.upperBound) * pointsPerFrame
        var radius = 16.0
        while true {
            let start = max(lower, x - radius)
            let end = min(upper, x + radius)
            // Include fractional-frame lines that round to a permitted endpoint.
            let origin = max(0, start - pointsPerFrame)
            let lines = ticks(scale: scale, offset: origin, width: end - origin + pointsPerFrame)
            let candidates = lines.lazy.map { tick in
                let rounded = max(0, tick.frame.rounded())
                return rounded >= Double(UInt64.max) ? UInt64.max : UInt64(rounded)
            }
            if let nearest = candidates.filter(bounds.contains).min(by: {
                abs(Double($0) - Double(frame)) < abs(Double($1) - Double(frame))
            }) {
                return nearest
            }
            if start == lower, end == upper { return nil }
            radius *= 2
        }
    }

    func snappedGridFrame(_ position: Double, within bounds: ClosedRange<Double>, scale: Double, bypass: Bool)
        -> (frame: Double, target: Double?) {
        let raw = position.rounded()
        let bounded = min(bounds.upperBound, max(bounds.lowerBound, raw))
        let target = !bypass && bounded == raw ? gridTarget(near: raw, within: bounds, scale: scale)?.frame : nil
        return (target ?? bounded, target)
    }

    func gridTarget(near frame: Double, within bounds: ClosedRange<Double>, scale: Double) -> GridTarget? {
        let raw = frame.rounded()
        let framesPerPoint = rate / scale
        guard bounds.contains(raw), framesPerPoint.isFinite, framesPerPoint > 0 else { return nil }

        let radius = 6 * framesPerPoint
        guard radius.isFinite else { return nil }
        // Include fractional grid lines that round up to a frame in the search range.
        let start = max(0, raw - radius - 1)
        let end = raw + radius + 1
        var best: GridTarget?
        for tick in ticks(scale: scale, offset: start / framesPerPoint, width: (end - start) / framesPerPoint) {
            let frame = tick.frame.rounded(.up)
            let distance = abs(frame - raw)
            guard distance <= radius, bounds.contains(frame) else { continue }
            let priority = tick.isBar ? 0 : tick.isBeat ? 1 : 2
            if let best, (best.priority, best.distance, best.frame) <= (priority, distance, frame) { continue }
            best = GridTarget(frame: frame, priority: priority, distance: distance)
        }
        return best
    }

    func gridSubdivisionQuarters(at frame: Double, scale: Double) -> Double {
        let meter = meter(at: frame)
        let pointsPerBeat = beatFrames(bpm: bpm(at: frame), meter: meter) * scale / rate
        return subdivisionStep(pointsPerBeat: pointsPerBeat) * meter.beatQuarters
    }

    private func beatFrames(bpm: Double, meter: Meter) -> Double {
        let frames = 60 * rate / bpm * meter.beatQuarters
        return boundaries.count > 1 ? frames.rounded() : frames
    }

    private func subdivisionStep(pointsPerBeat: Double) -> Double {
        // Match musical_time::Timeline: 10 points per subdivision.
        max(1.0 / 16, pow(2, ceil(log2(10 / max(0.001, pointsPerBeat)))))
    }

    func ticks(scale: Double, offset: Double, width: Double) -> [Tick] {
        guard scale.isFinite, scale > 0 else { return [] }
        var result: [Tick] = []
        let framesPerPoint = rate / scale
        let start = offset * framesPerPoint
        let end = (offset + width) * framesPerPoint
        let mapped = boundaries.count > 1
        let starts = [start] + boundaries.filter { $0 > start && $0 <= end }
        for (index, segment) in starts.enumerated() {
            let stop = index + 1 < starts.count ? starts[index + 1] : end
            let meter = meter(at: segment)
            let beatFrames = self.beatFrames(bpm: bpm(at: segment), meter: meter)
            let pointsPerBeat = max(0.001, beatFrames / framesPerPoint)

            let step = subdivisionStep(pointsPerBeat: pointsPerBeat)
            let barStep = meter.beatsPerBar * pow(2, max(0, ceil(log2(step / meter.beatsPerBar))))
            let labelStep = max(1, pow(2, ceil(log2(80 / pointsPerBeat))))
            let barLabels = meter.beatsPerBar * pow(2, max(0, ceil(log2(labelStep / meter.beatsPerBar))))
            let firstBeat = (quarter(at: segment) - meter.quarter) / meter.beatQuarters
            let lastBeat = (quarter(at: stop) - meter.quarter) / meter.beatQuarters
            guard firstBeat.isFinite, lastBeat.isFinite, barStep.isFinite else { continue }
            for spacing in [step, barStep] {
                let first = max(0, floor(firstBeat / spacing))
                let count = Int(min(20_000, max(0, floor(lastBeat / spacing) - first + 2)))
                for i in 0..<count {
                    let beat = (first + Double(i)) * spacing
                    let quarter = meter.quarter + beat * meter.beatQuarters
                    let frame = mapped ? ceil(frame(at: quarter)) : frame(at: quarter)
                    guard frame >= start, frame <= end, frame >= segment,
                          index == starts.count - 1 || frame < stop else { continue }
                    let isBeat = abs(beat - beat.rounded()) < 1e-7
                    let part = beat.rounded().truncatingRemainder(dividingBy: meter.beatsPerBar)
                    let isBar = isBeat && part == 0
                    let bar = meter.bar + floor(beat / meter.beatsPerBar)
                    let label: String?
                    if mapped {
                        label = isBar ? Self.number(bar)
                            : isBeat && pointsPerBeat >= 80 ? "\(Self.number(bar)).\(Self.number(part + 1))" : nil
                    } else if labelStep >= meter.beatsPerBar {
                        label = isBar && beat.truncatingRemainder(dividingBy: barLabels) == 0 ? Self.number(bar) : nil
                    } else {
                        label = isBeat && part.truncatingRemainder(dividingBy: labelStep) == 0
                            && (isBar || part + labelStep <= meter.beatsPerBar)
                            ? "\(Self.number(bar)).\(Self.number(part + 1))" : nil
                    }
                    result.append(Tick(x: frame / framesPerPoint - offset, frame: frame, beat: beat, isBar: isBar,
                                       isBeat: isBeat, label: label))
                }
            }
        }

        var previousLabel = -Double.infinity
        var unique: [Tick] = []
        for var tick in result.sorted(by: { $0.x < $1.x }) {
            if let last = unique.last, tick.x - last.x < 0.01 { continue }
            if mapped, tick.label != nil {
                if tick.x - previousLabel < 80 { tick.label = nil }
                else { previousLabel = tick.x }
            }
            unique.append(tick)
        }
        return unique
    }

    private static func floorIndex<Element>(_ segments: [Element], includes: (Element) -> Bool) -> Int {
        var low = 0
        var high = segments.count
        while low < high {
            let middle = low + (high - low) / 2
            if includes(segments[middle]) { low = middle + 1 }
            else { high = middle }
        }
        return max(0, low - 1)
    }

    private static func number(_ value: Double) -> String {
        String(format: "%.0f", value)
    }
}
