import SwiftUI

struct TimelineTrackKnob: View {
    enum Kind {
        case pan, gain

        var label: String { self == .pan ? "Pan" : "Gain" }

        // The shared SoundDesk gain scale puts unity at the center, with a logarithmic tail.
        private static let gainMarks: [(Double, Double)] = [
            (-60, 0.05), (-40, 0.1), (-30, 0.175), (-20, 0.25), (-15, 0.30),
            (-10, 0.35), (-6, 0.40), (-3, 0.45), (0, 0.5), (12, 1)
        ]

        func position(_ value: Double) -> Double {
            switch self {
            case .pan:
                return min(1, max(0, (value + 1) / 2))
            case .gain:
                if value <= -1000 { return 0 }
                if value < -60 { return 0.05 * pow(10, (value + 60) / 20) }
                for (lower, upper) in zip(Self.gainMarks, Self.gainMarks.dropFirst()) where value <= upper.0 {
                    return lower.1 + (upper.1 - lower.1) * (value - lower.0) / (upper.0 - lower.0)
                }
                return 1
            }
        }

        func value(at position: Double) -> Double {
            switch self {
            case .pan:
                return 2 * position - 1
            case .gain:
                if position == 0 { return -1000 }
                if position < 0.05 { return -60 + 20 * log10(position / 0.05) }
                for (lower, upper) in zip(Self.gainMarks, Self.gainMarks.dropFirst()) where position <= upper.1 {
                    return lower.0 + (upper.0 - lower.0) * (position - lower.1) / (upper.1 - lower.1)
                }
                return 12
            }
        }

        func description(of value: Double) -> String {
            switch self {
            case .pan:
                let percent = Int((abs(value) * 100).rounded())
                return percent == 0 ? "Center" : "\(percent)% \(value < 0 ? "left" : "right")"
            case .gain:
                return value <= -1000 ? "−∞ dB" : value.formatted(.number.precision(.fractionLength(1))) + " dB"
            }
        }
    }

    let kind: Kind
    let trackName: String
    let accent: Color
    let railColor: Color
    @Binding var value: Double
    var liveEdit: TimelineEffectKnobEdit<Double>?
    let onCommit: (Double) -> Void
    @State private var dragStart: Double?
    @State private var draft: Double?
    @Environment(\.isEnabled) private var enabled

    static let slotSize = 28.0
    private static let controlSize = 22.0

    var body: some View {
        let position = kind.position(draft ?? value)
        let resetPosition = kind.position(0)
        let description = kind.description(of: draft ?? value)
        let face = TimelineKnobFace(position: position, zero: kind == .pan ? 0.5 : 0, accent: accent,
                                    railColor: railColor, size: Self.controlSize)
            .contentShape(Rectangle())
        Group {
            if let liveEdit {
                face.modifier(TimelineEffectKnobDrag(draft: $draft, value: value, enabled: enabled, edit: liveEdit,
                                                    changed: { movement, previous, _ in
                    let raw = kind.position(value) - movement.translation.height / 96
                    let snapped = TimelineControlDetents.snappedPosition(raw, to: resetPosition, travel: 96)
                    return adjustedValue(at: snapped, previous: previous)
                }))
            } else {
                face.gesture(DragGesture(minimumDistance: 2)
                    .onChanged {
                        if dragStart == nil { dragStart = position }
                        let raw = (dragStart ?? position) - $0.translation.height / 96
                        let snapped = TimelineControlDetents.snappedPosition(raw, to: resetPosition, travel: 96)
                        value = adjustedValue(at: snapped, previous: value)
                    }
                    .onEnded { _ in
                        dragStart = nil
                        onCommit(value)
                    })
            }
        }
        .onTapGesture(count: 2) { commitPosition(resetPosition) }
        .help("\(kind.label): \(description)")
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(kind.label) \(trackName)")
        .accessibilityValue(description)
        .accessibilityAdjustableAction {
            switch $0 {
            case .increment: commitPosition(position + 0.01)
            case .decrement: commitPosition(position - 0.01)
            @unknown default: return
            }
        }
        .frame(width: Self.slotSize, height: Self.slotSize)
    }

    private func commitPosition(_ position: Double) {
        guard enabled, liveEdit?.pending != true else { return }
        let next = adjustedValue(at: position, previous: value)
        if let liveEdit {
            if next != value { _ = liveEdit.commit(next) }
        } else {
            value = next
            onCommit(next)
        }
    }

    private func adjustedValue(at position: Double, previous: Double) -> Double {
        let next = min(1, max(0, position))
        if TimelineControlDetents.reachesIndicator(from: kind.position(previous), to: next,
                                                   at: TimelineKnobFace.centerIndicator) {
            TimelineSnapFeedback<Double>.pulse()
        }
        return kind.value(at: next)
    }
}


struct TimelineModulationAction: Equatable {
    let id: String
    let perform: () -> Void

    static func == (lhs: Self, rhs: Self) -> Bool { lhs.id == rhs.id }
}

extension EnvironmentValues {
    @Entry var timelineOpenModulation: TimelineModulationAction?
}

struct TimelineKnobFace: View {
    static let regularSize: CGFloat = 28
    static let compactSize: CGFloat = 20
    static let centerIndicator = [0.5]

    let position: Double
    let zero: Double
    let accent: Color
    let railColor: Color
    let size: CGFloat
    var choiceAngle: Double? = nil
    var referencePositions: [Double] = []
    var primaryReference = 0.5
    var modulated = false
    var modulationRange: [Double]? = nil
    var modulationPositions: [Double] = []
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.timelineOpenModulation) private var openModulation

    var body: some View {
        let paintScale = size / 28
        // The input surface can be close to the strip color, especially in Graphite.
        let recessedRail = railColor.mix(with: .black, by: colorScheme == .dark ? 0.45 : 0.12)
        Canvas { context, bounds in
            let center = CGPoint(x: bounds.width / 2, y: bounds.height / 2)
            // Include the visible face outline in the egui size because the arc meets it here.
            let faceRadius = 10 * paintScale
            let outerRadius = 13 * paintScale
            let arcWidth = outerRadius - faceRadius
            let arcRadius = faceRadius + arcWidth / 2
            let face = CGRect(x: center.x - faceRadius, y: center.y - faceRadius,
                              width: 2 * faceRadius, height: 2 * faceRadius)
            context.fill(Path(ellipseIn: face), with: .color(.primary.opacity(0.05)))
            context.stroke(Path(ellipseIn: face), with: .color(.primary.opacity(0.13)), lineWidth: 1)
            func angle(_ position: Double) -> Angle { .degrees(135 + position * 270) }
            func arc(_ start: Double, _ end: Double) -> Path {
                Path { $0.addArc(center: center, radius: arcRadius, startAngle: angle(start),
                                 endAngle: angle(end), clockwise: false) }
            }
            if choiceAngle == nil {
                context.stroke(arc(0, 1), with: .color(recessedRail), lineWidth: arcWidth)
                if position != zero {
                    context.stroke(arc(min(zero, position), max(zero, position)), with: .color(accent), lineWidth: arcWidth)
                }
                let marks = referencePositions.isEmpty ? Self.centerIndicator : referencePositions
                for mark in marks {
                    let radians = angle(mark).radians
                    let emphasized = mark == primaryReference
                    let innerRadius = (emphasized ? 11 : 12) * paintScale
                    let outerRadius = (emphasized ? 14 : 13.5) * paintScale
                    let tick = Path {
                        $0.move(to: CGPoint(x: center.x + cos(radians) * innerRadius,
                                            y: center.y + sin(radians) * innerRadius))
                        $0.addLine(to: CGPoint(x: center.x + cos(radians) * outerRadius,
                                               y: center.y + sin(radians) * outerRadius))
                    }
                    context.stroke(tick, with: .color(.secondary.opacity(emphasized ? 1 : 0.7)), lineWidth: 1)
                }
            } else {
                let rail = CGRect(x: center.x - arcRadius, y: center.y - arcRadius,
                                  width: 2 * arcRadius, height: 2 * arcRadius)
                context.stroke(Path(ellipseIn: rail), with: .color(recessedRail), lineWidth: arcWidth)
            }
            let radians = choiceAngle.map { Angle.degrees($0).radians } ?? angle(position).radians
            let pointer = Path {
                $0.move(to: CGPoint(x: center.x + cos(radians) * 2 * size / 22, y: center.y + sin(radians) * 2 * size / 22))
                $0.addLine(to: CGPoint(x: center.x + cos(radians) * 5 * size / 22, y: center.y + sin(radians) * 5 * size / 22))
            }
            context.stroke(pointer, with: .color(.primary), lineWidth: 1)
            if modulated {
                let radius = 15 * paintScale
                func dot(_ point: CGPoint, diameter: CGFloat, color: Color) {
                    let size = diameter * paintScale
                    let rect = CGRect(x: point.x - size / 2, y: point.y - size / 2, width: size, height: size)
                    context.fill(Path(ellipseIn: rect), with: .color(color))
                }
                let color = Color.secondary
                if let range = modulationRange, range.count == 2 {
                    let modulationArc = Path {
                        $0.addArc(center: center, radius: radius, startAngle: angle(range[0]),
                                  endAngle: angle(range[1]), clockwise: false)
                    }
                    context.stroke(modulationArc, with: .color(color), lineWidth: paintScale)
                }
                for position in modulationPositions {
                    let phase = angle(position).radians
                    dot(CGPoint(x: center.x + cos(phase) * radius, y: center.y + sin(phase) * radius),
                        diameter: 4, color: color)
                }
                if openModulation == nil {
                    let center = CGPoint(x: center.x + 12 * paintScale, y: center.y - 13 * paintScale)
                    if modulationRange != nil {
                        dot(center, diameter: 4, color: color)
                    } else {
                        let radius = 2 * paintScale
                        let rect = CGRect(x: center.x - radius, y: center.y - radius,
                                          width: radius * 2, height: radius * 2)
                        context.stroke(Path(ellipseIn: rect), with: .color(color), lineWidth: paintScale)
                    }
                }
            }
        }
        .frame(width: modulated ? size * 1.3 : size, height: modulated ? size * 1.3 : size)
        .frame(width: size, height: size)
        .overlay {
            if modulated, let openModulation {
                Button(action: openModulation.perform) {
                    Circle().fill(modulationRange == nil ? .clear : Color.secondary)
                        .overlay { Circle().strokeBorder(.secondary, lineWidth: paintScale) }
                        .frame(width: 4 * paintScale, height: 4 * paintScale)
                        .frame(width: 12, height: 12)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Show Modulation")
                .offset(x: 12 * paintScale, y: -13 * paintScale)
                .timelineStripDragControl()
            }
        }
    }
}
