#if os(macOS)
import AppKit
#else
import UIKit
#endif

struct TimelineSnapFeedback<Target: Equatable> {
    private var target: Target?

    mutating func reached(_ next: Target?) -> Bool {
        let reachedTarget = next != nil && next != target
        target = next
        return reachedTarget
    }

    @MainActor
    mutating func update(_ next: Target?) {
        if reached(next) { Self.pulse() }
    }

    @MainActor
    static func pulse() {
#if os(macOS)
        NSHapticFeedbackManager.defaultPerformer.perform(.alignment, performanceTime: .now)
#else
        UISelectionFeedbackGenerator().selectionChanged()
#endif
    }

    mutating func reset(to value: Target? = nil) { target = value }
}

enum ControlDetents {
    static func snappedPosition(_ position: Double, to target: Double, travel: CGFloat) -> Double {
        let bounded = min(1, max(0, position))
        return abs(bounded - target) * travel <= 2.5 ? target : bounded
    }

    static func reachesIndicator(from previous: Double, to current: Double, at indicators: [Double]) -> Bool {
        indicators.contains { mark in
            (previous < mark && current >= mark) || (previous > mark && current <= mark)
        }
    }
}
