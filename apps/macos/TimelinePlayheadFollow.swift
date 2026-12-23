struct TimelinePlayheadFollow {
    private var lastFrame: UInt64?
    private var suspended = false

    var isTracking: Bool { lastFrame != nil }

    mutating func suspend() {
        suspended = lastFrame != nil
    }

    mutating func offset(
        frame: UInt64, x: Double, offset: Double, viewport: Double, contentWidth: Double,
        playing: Bool, canScroll: Bool, looping: Bool
    ) -> Double? {
        guard playing else {
            self = Self()
            return nil
        }
        let previous = lastFrame
        lastFrame = frame
        guard canScroll, viewport > 0 else { return nil }

        let margin = min(96, viewport * 0.2)
        let edge = viewport - margin
        let visibleX = x - offset
        if suspended {
            suspended = !(0..<edge).contains(visibleX)
            return nil
        }
        guard previous != frame else { return nil }

        let target: Double
        if visibleX > edge {
            target = x - edge
        } else if looping, visibleX < 0, let previous, frame < previous {
            target = x - margin
        } else {
            return nil
        }
        let bounded = min(max(0, contentWidth - viewport), max(0, target))
        return bounded == offset ? nil : bounded
    }
}
