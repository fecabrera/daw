#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct InstrumentStripBank<Strip: View>: View {
    let ids: [UUID]
    let width: CGFloat
    let editable: Bool
    var redirect: EffectStripDragRedirect? = nil
    var copy: ((UUID, Int) -> Void)? = nil
    let move: (UUID, Int) -> Void
    @ViewBuilder let strip: (Int) -> Strip

    @State private var drag: EffectStripDragPreview?
    @State private var order: [UUID] = []
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        let layout = EffectStripDragLayout(widths: Array(repeating: width, count: ids.count), gap: 4)
        HStack(spacing: 4) {
            ForEach(Array(ids.enumerated()), id: \.element) { index, _ in
                strip(index)
                    .effectStripOffset(order == ids ? drag : nil, index: index, layout: layout, animate: true)
            }
        }
        .effectStripMonitor(enabled: editable && enabled, strips: ids, layout: layout, allowsCopy: copy != nil,
                                    allowsCrossAxisDrag: redirect != nil, redirect: redirect) { preview in
            if preview != nil { order = ids }
            drag = preview
        } commit: { id, source, drop in
            guard let target = drop.target else { return }
            if drop.copying { copy?(id, target) }
            else if target != source { move(id, target) }
        }
        .onChange(of: editable) { _, enabled in if enabled || drag?.held == true { drag = nil } }
        .onChange(of: ids) { _, _ in drag = nil }
    }
}

struct InstrumentValueField: View {
    let name: String
    let value: Double
    let range: ClosedRange<Double>
    let precision: Int
    let step: Double
    let edit: EffectKnobEdit<Double>
    var format: ((Double) -> String)?
    var parse: ((String) -> Double?)?

    @State private var draft: Double?
    @State private var entry = ""
    @State private var editing = false
    @FocusState private var focused: Bool
    @Environment(\.isEnabled) private var enabled

    private var formatted: String {
        let displayed = draft ?? value
        return format?(displayed) ?? displayed.formatted(.number.precision(.fractionLength(precision)).grouping(.never))
    }

    var body: some View {
        Group {
            if editing {
                TextField(name, text: $entry)
                    .textFieldStyle(.plain)
                    .multilineTextAlignment(.center)
                    .focused($focused)
                    .onAppear { focused = true }
                    .onChange(of: focused) { _, active in if !active { editing = false } }
                    .onSubmit {
                        let parsed = parse?(entry) ?? (try? Double(entry, format: .number))
                        if let parsed, parsed.isFinite { submit(parsed) }
                        focused = false
                    }
                    .onExitCommand { focused = false }
            } else {
                Text(formatted)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .contentShape(Rectangle())
                    .onTapGesture(count: 2) {
                        guard enabled, !edit.pending else { return }
                        entry = formatted
                        editing = true
                    }
                    .modifier(EffectKnobDrag(draft: $draft, value: value, enabled: enabled, edit: edit,
                                                    changed: { gesture, previous, _ in
                        let units = ((gesture.translation.width - gesture.translation.height) / (precision == 0 ? 7 : 1)).rounded()
                        let next = bounded(value + units * step)
                        if precision == 0, previous != next { TimelineSnapFeedback<Double>.pulse() }
                        return next
                    }))
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(name)
                    .accessibilityValue(formatted)
                    .accessibilityAdjustableAction { direction in
                        switch direction {
                        case .increment: submit(value + step)
                        case .decrement: submit(value - step)
                        @unknown default: break
                        }
                    }
            }
        }
        .font(.system(size: 11).monospacedDigit())
        .frame(maxWidth: .infinity)
        .help(name)
    }

    private func bounded(_ value: Double) -> Double {
        min(range.upperBound, max(range.lowerBound, (value / step).rounded() * step))
    }

    private func submit(_ next: Double) {
        guard enabled, !edit.pending, bounded(next) != value else { return }
        _ = edit.commit(bounded(next))
    }
}

struct ComponentTrace: View {
    let points: [CGPoint]
    let color: Color

    var body: some View {
        Canvas { context, size in
            let middle = size.height / 2
            context.stroke(Path { line in
                line.move(to: CGPoint(x: 0, y: middle))
                line.addLine(to: CGPoint(x: size.width, y: middle))
            }, with: .color(.secondary.opacity(0.25)))
            context.stroke(Path { line in
                line.addLines(points.map { CGPoint(x: $0.x * size.width, y: $0.y * size.height) })
            }, with: .color(color), lineWidth: 1)
        }
        .background(.black.opacity(0.2), in: .rect(cornerRadius: 2))
        .accessibilityHidden(true)
    }

    static func waveform(_ wave: String) -> [CGPoint] {
        if wave == "square" {
            return [CGPoint(x: 0, y: 0.1), CGPoint(x: 0.5, y: 0.1), CGPoint(x: 0.5, y: 0.9), CGPoint(x: 1, y: 0.9)]
        }
        if wave.hasSuffix("_noise") {
            let samples: [Double] = [0.14, -0.85, 0.2, 0.63, -0.44, 0.91, 0.73, -0.32, 0.41, -0.94, -0.11, -0.67,
                                     0.3, -0.02, 0.85, 0.18, -0.27, 0.13, -0.76, 0.35, 0.56, -0.3, 0.74, -0.23]
            let memory = wave == "brown_noise" ? 0.84 : wave == "pink_noise" ? 0.52 : 0.0
            var previous = 0.0
            return samples.enumerated().map { index, sample in
                previous = previous * memory + sample * (1 - memory)
                return CGPoint(x: Double(index) / Double(samples.count - 1), y: 0.5 - previous * 0.4)
            }
        }
        return (0...48).map { index in
            let x = Double(index) / 48
            let amplitude: Double = switch wave {
            case "triangle": 1 - 4 * abs(x - 0.5)
            case "saw": 2 * x - 1
            default: sin(x * 2 * .pi)
            }
            return CGPoint(x: x, y: 0.5 - amplitude * 0.4)
        }
    }

    static func noiseSpectrum(_ kind: String, tilt: Double) -> [CGPoint] {
        let slope: Double = kind == "brown" ? -6 : kind == "pink" ? -3 : 0
        return (0...64).map { index in
            let x = Double(index) / 64
            let octaves = log2(0.02 * pow(1000, x))
            let db = slope * octaves + tilt * 6 * tanh(octaves / 3)
            return CGPoint(x: x, y: 0.5 - min(36, max(-36, db)) / 72)
        }
    }
}

struct InstrumentSamplePlot: View {
    let name: String
    let waveform: SoundDeskProject.Waveform?
    let clock: ProjectClock
    let rate: Double
    let length: Double
    let start: Double
    let end: Double
    let outputLength: Double?
    let accent: Color
    let position: () -> Double?
    var grains: () -> InstrumentDisplay.Grains? = { nil }
    let commit: (Double, Double) -> Void

    @Environment(\.isEnabled) private var enabled
    @State private var draft: ClosedRange<Double>?
    @State private var cancelled = false
    @GestureState private var tracking = false

    var body: some View {
        GeometryReader { geometry in
            let width = max(1, geometry.size.width)
            let scale = width * rate / length / max(0.000_001, (outputLength ?? end - start) / (end - start))
            let ticks = clock.ticks(scale: scale, offset: 0, width: width)
            VStack(spacing: 0) {
                Text(name)
                    .font(.system(size: 10, weight: .semibold)).lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 5)
                    .frame(height: 17)
                    .background(accent.opacity(0.22))
                Canvas { context, size in
                    let waveformRect = CGRect(x: 0, y: 14, width: size.width, height: size.height - 14)
                    let region = draft ?? start...end
                    let selected = CGRect(x: size.width * region.lowerBound / length, y: waveformRect.minY,
                                          width: size.width * (region.upperBound - region.lowerBound) / length,
                                          height: waveformRect.height)
                    context.fill(Path(selected), with: .color(accent.opacity(0.15)))
                    for tick in ticks {
                        context.stroke(Path { line in
                            line.move(to: CGPoint(x: tick.x, y: tick.isBeat ? 0 : 7))
                            line.addLine(to: CGPoint(x: tick.x, y: size.height))
                        }, with: .color(.secondary.opacity(tick.isBar ? 0.5 : 0.22)), lineWidth: 0.75)
                        if let label = tick.label {
                            context.draw(Text(label).font(.system(size: 8).monospacedDigit()).foregroundStyle(.secondary),
                                         at: CGPoint(x: tick.x + 3, y: 7), anchor: .leading)
                        }
                    }
                    if let waveform, waveform.binCount > 0 {
                        SoundDeskWorkspace.paintWaveform(waveform, bounds: waveformRect, ink: .secondary, context: context) { _ in 1 }
                    }
                    context.stroke(Path(selected), with: .color(accent.opacity(0.7)), lineWidth: 1)
                }
                .overlay(alignment: .topLeading) {
                    SoundDeskLiveView {
                        if let grains = grains() {
                            Canvas { context, size in
                                let span = end - start
                                let lower = min(span, max(0, grains.scan - grains.jitter * span))
                                let upper = min(span, max(0, grains.scan + grains.jitter * span))
                                let range = CGRect(x: width * (start + lower) / length, y: 14,
                                                   width: width * (upper - lower) / length,
                                                   height: max(0, size.height - 14))
                                context.fill(Path(range), with: .color(accent.opacity(0.15)))
                                for position in grains.positions where (0...span).contains(position) {
                                    let x = width * (start + position) / length
                                    let line = Path {
                                        $0.move(to: CGPoint(x: x, y: 14))
                                        $0.addLine(to: CGPoint(x: x, y: size.height))
                                    }
                                    context.stroke(line, with: .color(.secondary), lineWidth: 1)
                                }
                            }
                        }
                        if let position = position(), position >= 0 {
                            let source = start + position * (end - start) / max(1, outputLength ?? end - start)
                            if source <= end {
                                Rectangle().fill(accent).frame(width: 1)
                                    .padding(.top, 14)
                                    .offset(x: width * source / length)
                            }
                        }
                    }
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                }
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 2)
                    .updating($tracking) { _, active, _ in active = true }
                    .onChanged { drag in
                        guard enabled, !cancelled else { return }
                        let anchor = frame(at: drag.startLocation.x, width: width, ticks: ticks)
                        let target = frame(at: drag.location.x, width: width, ticks: ticks)
                        if abs(drag.startLocation.x - width * start / length) <= 5 {
                            draft = min(target, end - 1)...end
                        } else if abs(drag.startLocation.x - width * end / length) <= 5 {
                            draft = start...max(target, start + 1)
                        } else if target != anchor {
                            draft = min(anchor, target)...max(anchor, target)
                        }
                    }
                    .onEnded { _ in
                        if enabled, !cancelled, let draft, draft != start...end {
                            commit(draft.lowerBound, draft.upperBound)
                        }
                        draft = nil
                    })
            }
        }
        .onExitCommand { cancelled = true; draft = nil }
        .onChange(of: tracking) { _, active in if !active { cancelled = false; draft = nil } }
        .background(.black.opacity(0.18), in: .rect(cornerRadius: 3))
        .clipShape(.rect(cornerRadius: 3))
        .accessibilityLabel("Sample Waveform")
        .accessibilityValue(name)
    }

    private func frame(at x: CGFloat, width: CGFloat, ticks: [ProjectClock.Tick]) -> Double {
        let snap = SoundDeskInput.event?.modifierFlags.contains(.shift) != true
        let x = snap ? ticks.min(by: { abs($0.x - x) < abs($1.x - x) })
            .flatMap { abs($0.x - x) <= 6 ? $0.x : nil } ?? x : x
        return min(length, max(0, (x * length / width).rounded()))
    }
}
