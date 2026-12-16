import SwiftUI

struct TimelineEffectChoice: View {
    enum Style { case diagrams, twoWay, rate }

    let name: String
    let labels: [String]
    let selection: Int
    let style: Style
    let accent: Color
    let railColor: Color
    var diagrams: [[CGPoint]] = []
    var reset = 0
    var stripControl = false
    var knobSize: CGFloat? = nil
    var modulation: () -> TimelineModulationIndicator? = { nil }
    let liveEdit: TimelineEffectKnobEdit<Int>
    let submit: (Int) -> Void

    @State private var draft: Int?
    @Environment(\.isEnabled) private var enabled
    @Environment(\.timelineOpenModulation) private var openModulation

    private var current: Int { draft ?? selection }

    var body: some View {
        Group {
            switch style {
            case .diagrams:
                ZStack {
                    knob
                    ForEach(labels.indices, id: \.self) { index in
                        choiceButton(index) {
                            Path { path in
                                path.addLines(diagrams[index].map { CGPoint(x: $0.x * 10 + 6, y: $0.y * 8 + 4) })
                            }
                            .stroke(style: StrokeStyle(lineWidth: 1.25, lineCap: .round, lineJoin: .round))
                            .frame(width: 12, height: 8)
                        }
                        .offset(x: cos(angle(index).radians) * 22, y: sin(angle(index).radians) * 22)
                    }
                }
                .frame(height: 55)
            case .twoWay:
                VStack(spacing: 1) {
                    HStack(spacing: 10) {
                        ForEach(labels.indices, id: \.self) { index in
                            choiceButton(index) { Text(labels[index]).font(.caption2) }
                        }
                    }
                    knob
                }
                .frame(height: stripControl ? 42 : 48)
            case .rate:
                VStack(spacing: 1) {
                    Text(labels[current]).font(.caption.monospacedDigit())
                    knob
                    Text("\(labels[0])   \(labels[labels.count - 1])")
                        .font(.system(size: 8, weight: .medium))
                        .lineLimit(1)
                }
                .frame(height: 51)
            }
        }
        .frame(maxWidth: .infinity)
    }

    private var knob: some View {
        let indicator = modulation()
        let count = Double(max(1, labels.count - 1))
        return TimelineKnobFace(position: Double(current) / count, zero: 0,
                         accent: accent, railColor: railColor,
                         size: knobSize ?? (stripControl ? TimelineKnobFace.compactSize : TimelineKnobFace.regularSize),
                         choiceAngle: pointerAngle, modulated: indicator != nil,
                         modulationRange: indicator?.range?.map { $0 / count },
                         modulationPositions: [indicator?.live, indicator?.high].compactMap { $0 }.map { $0 / count })
            .contentShape(Rectangle())
            .modifier(TimelineEffectKnobDrag(draft: $draft, value: selection, enabled: enabled, edit: liveEdit,
                                            changed: { value, previous, _ in
                let step: CGFloat = style == .rate ? 4 : 13
                let next = bounded(selection + Int(((value.translation.width - value.translation.height) / step).rounded()))
                if next != previous { TimelineSnapFeedback<Int>.pulse() }
                return next
            }))
            .onTapGesture(count: 2) { if enabled { choose(reset) } }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(name)
            .accessibilityValue(labels[current])
            .accessibilityActions {
                if indicator != nil, let openModulation {
                    Button("Show Modulation", action: openModulation.perform)
                }
            }
            .accessibilityAdjustableAction { direction in
                guard enabled else { return }
                switch direction {
                case .increment: choose(bounded(selection + 1))
                case .decrement: choose(bounded(selection - 1))
                @unknown default: break
                }
            }
            .help("\(name): \(labels[current])")
            .timelineStripDragControl(stripControl)
    }

    private var pointerAngle: Double? {
        switch style {
        case .diagrams: angle(current).degrees
        case .twoWay: current == 0 ? -135 : -45
        case .rate: nil
        }
    }

    private func choiceButton<Label: View>(_ index: Int, @ViewBuilder label: () -> Label) -> some View {
        Button { choose(index) } label: {
            label()
                .frame(minWidth: 15, minHeight: 14)
                .contentShape(Rectangle())
                .foregroundStyle(current == index ? accent : .secondary)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(name): \(labels[index])")
        .accessibilityAddTraits(current == index ? .isSelected : [])
        .help(labels[index])
        .timelineStripDragControl(stripControl)
    }

    private func choose(_ index: Int) {
        guard index != selection else { return }
        TimelineSnapFeedback<Int>.pulse()
        submit(index)
    }

    private func bounded(_ index: Int) -> Int {
        if style == .diagrams { return (index % labels.count + labels.count) % labels.count }
        return min(labels.count - 1, max(0, index))
    }

    private func angle(_ index: Int) -> Angle {
        .degrees(-90 + 360 * Double(index) / Double(labels.count))
    }

    static func diagram(_ option: String) -> [CGPoint] {
        switch option {
        case "off": return points([0.5, 0.5])
        case "mid_scoop": return points([0.5, 0.7, 1, 0.7, 0.5])
        case "mid_hump": return points([0.5, 0.3, 0, 0.3, 0.5])
        case "mid_hump_bass_cut": return points([1, 0.8, 0, 0.3, 0.5])
        case "triangle": return points([1, 0, 1])
        case "saw_up": return [CGPoint(x: -0.5, y: 0.5), CGPoint(x: 0, y: -0.5),
                               CGPoint(x: 0, y: 0.5), CGPoint(x: 0.5, y: -0.5)]
        case "saw_down": return diagram("saw_up").map { CGPoint(x: $0.x, y: -$0.y) }
        case "square": return [CGPoint(x: -0.5, y: 0.5), CGPoint(x: -0.5, y: -0.5),
                               CGPoint(x: 0, y: -0.5), CGPoint(x: 0, y: 0.5),
                               CGPoint(x: 0.5, y: 0.5), CGPoint(x: 0.5, y: -0.5)]
        default:
            return points((0...24).map { index in
                let x = Double(index) / 24
                let lowPass = 1 / (1 + exp((x - 0.5) * 12))
                let bandPass = exp(-pow((x - 0.5) * 5, 2))
                switch option {
                case "low_pass": return 1 - lowPass
                case "high_pass": return lowPass
                case "band_pass": return 1 - bandPass
                case "notch": return bandPass
                default: return 0.5 - sin(x * 2 * .pi) / 2
                }
            })
        }
    }

    private static func points(_ values: [Double]) -> [CGPoint] {
        values.enumerated().map { CGPoint(x: Double($0.offset) / Double(values.count - 1) - 0.5, y: $0.element - 0.5) }
    }
}
