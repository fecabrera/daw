import Foundation

struct TimelineTempoDragMotion {
    private enum Direction { case time, tempo }

    let allowsTimeMove: Bool
    private var direction: Direction?
    private var anchor = CGSize.zero
    private var previous = CGSize.zero
    private var offset = CGSize.zero

    init(allowsTimeMove: Bool) {
        self.allowsTimeMove = allowsTimeMove
    }

    mutating func move(to translation: CGSize) -> CGSize {
        guard translation != previous else { return offset }
        let dx = translation.width - previous.width
        let dy = translation.height - previous.height
        previous = translation
        if direction == nil {
            direction = allowsTimeMove && abs(dx) > abs(dy) ? .time : .tempo
            anchor = translation
        }
        let tolerance: CGFloat = 12
        let cross = direction == .time ? translation.height - anchor.height : translation.width - anchor.width
        if allowsTimeMove && abs(cross) >= tolerance {
            let excess = cross - (cross < 0 ? -tolerance : tolerance)
            if direction == .time {
                direction = .tempo
                offset.height += excess
            } else {
                direction = .time
                offset.width += excess
            }
            anchor = translation
        } else if direction == .time {
            offset.width += dx
        } else {
            offset.height += dy
        }
        return offset
    }
}

struct TimelineReadoutMotion {
    private var lastY = 0.0
    private(set) var units = 0.0

    mutating func move(to y: Double, pointsPerStep: Double, fine: Bool, limits: ClosedRange<Double>?) -> Bool {
        let delta = lastY - y
        guard delta != 0 else { return false }
        lastY = y
        units += delta * (fine ? 0.1 : 1) / pointsPerStep
        if let limits { units = min(limits.upperBound, max(limits.lowerBound, units)) }
        return true
    }
}

enum TimelineTimingReadout {
    static func tempoLimits(from bpm: Double) -> ClosedRange<Double> {
        (1 - bpm)...(Double(Float.greatestFiniteMagnitude) - bpm)
    }

    static func tempo(from bpm: Double, units: Double) -> Double {
        let adjusted = min(Double(Float.greatestFiniteMagnitude), max(1, bpm + units))
        return Double(Float(adjusted.rounded()))
    }

    static func signatureNumber(from value: UInt16, numerator: Bool, units: Double) -> UInt16 {
        let steps = Int(min(Double(Int32.max), max(Double(Int32.min), units)).rounded(.towardZero))
        guard steps != 0 else { return value }
        if numerator { return UInt16(clamping: max(1, Int(value) + steps)) }
        let denominators: [UInt16] = [2, 3, 4, 6, 8, 12, 16]
        let index = if steps > 0 {
            (denominators.firstIndex { $0 > value } ?? denominators.count) + steps - 1
        } else {
            (denominators.firstIndex { $0 >= value } ?? denominators.count) + steps
        }
        return denominators[max(0, min(denominators.count - 1, index))]
    }
}

struct TimelineClipDuration: Equatable {
    var frames: UInt64
    let sampleRate: UInt32
    let bpm: Double
    let signature: TimelineProject.Signature

    private var framesPerBeat: Double {
        Double(sampleRate) * 60 / bpm * 4 / Double(signature.denominator)
    }

    func text(bars: Bool) -> String {
        let beats = ((Double(frames) + 0.5) / framesPerBeat).rounded(.down)
        let count = beats >= Double(UInt64.max) ? UInt64.max : UInt64(beats)
        let beatsPerBar = UInt64(signature.numerator)
        return bars ? String(format: "%04llu", count / beatsPerBar) : String(format: "%02llu", count % beatsPerBar)
    }

    func shifted(by units: Double, bars: Bool, within bounds: ClosedRange<UInt64>) -> Self {
        let steps = (units + (units < 0 ? -1e-9 : 1e-9)).rounded(.towardZero)
        guard steps != 0 else { return self }
        let beats = steps * (bars ? Double(signature.numerator) : 1)
        let proposed = (Double(frames) + beats * framesPerBeat).rounded(.up)
        var next = self
        if proposed <= Double(bounds.lowerBound) { next.frames = bounds.lowerBound }
        else if proposed >= Double(bounds.upperBound) { next.frames = bounds.upperBound }
        else { next.frames = UInt64(proposed) }
        return next
    }
}
