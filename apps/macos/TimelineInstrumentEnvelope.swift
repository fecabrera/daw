import AppKit
import SwiftUI

struct TimelineEnvelopeContour {
    enum Curve: String, CaseIterable {
        case linear, exponential, logarithmic, sCurve = "s_curve"

        var label: String { self == .sCurve ? "S-curve" : rawValue.capitalized }

        func progress(_ position: Double, amount: Double, falling: Bool) -> Double {
            let index = Self.allCases.firstIndex(of: self) ?? 0
            return Double(timeline_audio_envelope_progress(UInt8(index), Float(position), Float(amount), falling))
        }

        func diagram(falling: Bool) -> [CGPoint] {
            (0...16).map {
                let x = Double($0) / 16
                let y = progress(x, amount: 0.65, falling: falling)
                return CGPoint(x: x - 0.5, y: falling ? y - 0.5 : 0.5 - y)
            }
        }
    }

    enum Stage: String, CaseIterable {
        case attack, decay, sustain, release

        var initialTime: Double {
            switch self {
            case .attack: 5
            case .decay: 100
            case .sustain: 0
            case .release: 200
            }
        }

        func durationPath(noteTiming: Bool) -> [String] {
            if noteTiming && self != .release { return [rawValue + "_note"] }
            return [rawValue, "time_ms"]
        }
    }

    let noteTiming: Bool
    let times: [Double]
    let curves: [Curve]
    let amounts: [Double]
    let sustain: Double

    init(value: ([String]) -> TimelineEffectValue?) {
        noteTiming = value(["timing"])?.choice == "note"
        let relative = noteTiming
        times = Stage.allCases.map { stage in
            if relative && (stage == .attack || stage == .decay) {
                return (value(stage.durationPath(noteTiming: true))?.number ?? 0) * 1000
            }
            return value(stage.durationPath(noteTiming: false))?.number ?? stage.initialTime
        }
        curves = Stage.allCases.map { Curve(rawValue: value([$0.rawValue, "shape"])?.choice ?? "") ?? .linear }
        amounts = Stage.allCases.map { value([$0.rawValue, "amount"])?.number ?? 0.5 }
        sustain = value(["sustain"])?.number ?? 0.8
    }

    private static let minimumWidth = 0.045
    private static let timedWidth = 1 - 0.20 - 3 * minimumWidth
    var totalTime: Double { times.reduce(0, +) }
    var edges: [Double] {
        let widths = times.map { Self.minimumWidth + Self.timedWidth * $0 / max(1, totalTime) }
        return [0, widths[0], widths[0] + widths[1], 1 - widths[3], 1]
    }

    func level(stage: Int, at position: Double) -> Double {
        let progress = curves[stage].progress(position, amount: amounts[stage], falling: stage != 0)
        switch stage {
        case 0: return progress
        case 1: return 1 + (sustain - 1) * progress
        case 2: return sustain
        default: return sustain * (1 - progress)
        }
    }

    func edit(handle: TimelineInstrumentEnvelopePlot.Handle, delta: CGSize, plot: CGRect) -> [TimelineInstrumentEdit.Parameter] {
        let stage = handle.stage
        let index = Stage.allCases.firstIndex(of: stage) ?? 0
        if handle.curve {
            let amount = min(1, max(0, amounts[index] - delta.height / plot.height))
            return amount == amounts[index] ? [] : [.init(path: [stage.rawValue, "amount"], value: .number(amount))]
        }
        let relative = noteTiming && stage != .release
        let milliseconds = delta.width * max(250, totalTime) / (Self.timedWidth * plot.width)
        let position = times[index] + (stage == .release ? -milliseconds : milliseconds)
        let duration = relative ? min(1, max(0, position / 1000)) : min(10000, max(0, position))
        let original = relative ? times[index] / 1000 : times[index]
        var edits: [TimelineInstrumentEdit.Parameter] = duration == original ? [] : [
            .init(path: stage.durationPath(noteTiming: noteTiming), value: .number(duration))
        ]
        if stage == .decay {
            let level = min(1, max(0, sustain - delta.height / plot.height))
            if level != sustain { edits.append(.init(path: ["sustain"], value: .number(level))) }
        }
        return edits
    }
}

struct TimelineInstrumentEnvelopePlot: View {
    struct Handle: Equatable {
        let stage: TimelineEnvelopeContour.Stage
        let curve: Bool

        var title: String {
            if curve { return stage.rawValue.capitalized + " Curve" }
            return stage == .decay ? "Decay and Sustain" : stage.rawValue.capitalized
        }
    }

    private struct Drag {
        let handle: Handle
        let base: TimelineEnvelopeContour
        var axis: Axis?
        var anchor = CGSize.zero
        var previous = CGSize.zero
        var offset = CGSize.zero

        mutating func movement(_ translation: CGSize) -> CGSize {
            guard handle.stage == .decay, !handle.curve else { return translation }
            let x = translation.width - previous.width
            let y = translation.height - previous.height
            defer { previous = translation }
            if axis == nil {
                axis = abs(x) > abs(y) ? .horizontal : .vertical
                anchor = translation
            }
            let cross = axis == .horizontal ? translation.height - anchor.height : translation.width - anchor.width
            let tolerance: CGFloat = 12
            if abs(cross) >= tolerance {
                let excess = cross - (cross < 0 ? -tolerance : tolerance)
                if axis == .horizontal {
                    offset.height += excess
                    axis = .vertical
                } else {
                    offset.width += excess
                    axis = .horizontal
                }
                anchor = translation
            } else if axis == .horizontal {
                offset.width += x
            } else {
                offset.height += y
            }
            return offset
        }
    }

    let contour: TimelineEnvelopeContour
    let powered: Bool
    let accent: Color
    let position: () -> TimelinePlayback.InstrumentPlotPosition?
    let edit: TimelineEffectKnobEdit<[TimelineInstrumentEdit.Parameter]>

    @Environment(\.isEnabled) private var enabled
    @GestureState private var tracking = false
    @State private var drag: Drag?
    @State private var hover: Handle?
    @State private var selected: Handle?
    @State private var cancelled = false
    @State private var sessionID = UUID()

    var body: some View {
        GeometryReader { geometry in
            let plot = CGRect(x: 27, y: 17, width: max(1, geometry.size.width - 51),
                              height: max(1, geometry.size.height - 36))
            Canvas { context, _ in draw(context, plot: plot) }
                .overlay {
                    TimelineLiveView {
                        if powered, let live = position(), (0...4).contains(live.position), (0...1).contains(live.level) {
                            let stage = min(3, Int(live.position))
                            let edges = contour.edges
                            let x = edges[stage] + (live.position - Double(stage)) * (edges[stage + 1] - edges[stage])
                            Circle().fill(accent).frame(width: 6, height: 6)
                                .position(x: plot.minX + x * plot.width, y: plot.maxY - live.level * plot.height)
                        }
                    }
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                }
                .contentShape(Rectangle())
                .onContinuousHover { phase in
                    switch phase {
                    case .active(let pointer): hover = enabled ? hitTest(pointer, plot: plot) : nil
                    case .ended: hover = nil
                    }
                }
                .help(hover?.title ?? "Envelope Shape")
                .gesture(plotGesture(in: plot))
        }
        .onChange(of: tracking) { _, active in
            if !active {
                edit.session.cancel(sessionID)
                cancelled = false
            }
        }
        .onDisappear { edit.session.cancel(sessionID) }
        .background(.black.opacity(0.21), in: .rect(cornerRadius: 3))
        .accessibilityLabel("Envelope Shape")
        .accessibilityValue(hover?.title ?? selected?.title ?? "")
    }

    private func plotGesture(in plot: CGRect) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($tracking) { _, active, _ in active = true }
            .onChanged { dragChanged($0, plot: plot) }
            .onEnded { dragEnded($0, plot: plot) }
    }

    private func dragChanged(_ gesture: DragGesture.Value, plot: CGRect) {
        guard enabled, !edit.pending, !cancelled else { return }
        if drag == nil {
            selected = hitTest(gesture.startLocation, plot: plot)
            guard let handle = selected else { return }
            drag = Drag(handle: handle, base: contour)
            edit.session.begin(sessionID) {
                drag = nil
                selected = nil
                cancelled = true
                edit.preview(nil)
            }
        }
        if gesture.translation != CGSize.zero, let values = update(gesture.translation, plot: plot) {
            edit.preview(values.isEmpty ? nil : values)
        }
    }

    private func dragEnded(_ gesture: DragGesture.Value, plot: CGRect) {
        defer { drag = nil }
        guard enabled, !cancelled, !edit.pending else { return }
        let values = update(gesture.translation, plot: plot) ?? []
        guard edit.session.finish(sessionID) else { return }
        if !values.isEmpty && edit.commit(values) { return }
        if gesture.translation != CGSize.zero { edit.preview(nil) }
    }

    private func update(_ translation: CGSize, plot: CGRect) -> [TimelineInstrumentEdit.Parameter]? {
        guard var drag else { return nil }
        let delta = drag.movement(translation)
        self.drag = drag
        return drag.base.edit(handle: drag.handle, delta: delta, plot: plot)
    }

    private func point(in plot: CGRect, stage: Int, progress: Double, edges: [Double]) -> CGPoint {
        let boundary = edges[stage] + progress * (edges[stage + 1] - edges[stage])
        return CGPoint(x: plot.minX + boundary * plot.width,
                       y: plot.maxY - contour.level(stage: stage, at: progress) * plot.height)
    }

    private func nodes(in plot: CGRect, edges: [Double]) -> [(Handle, CGPoint)] {
        [0, 1, 3].flatMap { index -> [(Handle, CGPoint)] in
            let stage = TimelineEnvelopeContour.Stage.allCases[index]
            let progress = index == 3 ? 0.0 : 1.0
            let timing = (Handle(stage: stage, curve: false), point(in: plot, stage: index, progress: progress, edges: edges))
            guard contour.curves[index] != .linear else { return [timing] }
            return [timing, (Handle(stage: stage, curve: true), point(in: plot, stage: index, progress: 0.5, edges: edges))]
        }
    }

    private func hitTest(_ pointer: CGPoint, plot: CGRect) -> Handle? {
        nodes(in: plot, edges: contour.edges)
            .map { ($0.0, hypot($0.1.x - pointer.x, $0.1.y - pointer.y)) }
            .filter { $0.1 <= ($0.0.curve ? 6.0 : 9.0) }
            .min { $0.1 < $1.1 }?.0
    }

    private func draw(_ context: GraphicsContext, plot: CGRect) {
        let edges = contour.edges
        let grid = Color.secondary.opacity(0.22)
        let axis = Color.secondary.opacity(0.9)
        let line: Color = powered ? axis : .secondary.opacity(0.5)
        for tick in 0...4 {
            let y = plot.minY + Double(tick) * plot.height / 4
            context.stroke(Path { path in
                path.move(to: CGPoint(x: plot.minX, y: y))
                path.addLine(to: CGPoint(x: plot.maxX, y: y))
            }, with: .color(grid), lineWidth: 0.75)
            if tick.isMultiple(of: 2) {
                let label = Text("\(100 - 25 * tick)%").font(.system(size: 9)).foregroundStyle(axis)
                context.draw(label, at: CGPoint(x: plot.minX - 4, y: y), anchor: .trailing)
            }
        }
        for (index, boundary) in edges.enumerated() {
            let x = plot.minX + boundary * plot.width
            context.stroke(Path { path in
                path.move(to: CGPoint(x: x, y: plot.minY))
                path.addLine(to: CGPoint(x: x, y: plot.maxY))
            }, with: .color(grid), lineWidth: 0.75)
            if index < 4 {
                let label = Text(["A", "D", "S", "R"][index]).font(.system(size: 9)).foregroundStyle(axis)
                context.draw(label, at: CGPoint(x: plot.minX + Double(index) * plot.width * 0.232, y: plot.maxY + 10))
            }
        }
        for stage in 0..<4 {
            let active = selected == Handle(stage: TimelineEnvelopeContour.Stage.allCases[stage], curve: false)
                || selected == Handle(stage: TimelineEnvelopeContour.Stage.allCases[stage], curve: true)
                || stage == 2 && selected?.stage == .decay
            let points = (0...25).map { point(in: plot, stage: stage, progress: Double($0) / 25, edges: edges) }
            context.stroke(Path { $0.addLines(points) }, with: .color(active ? accent : line), lineWidth: 1.35)
        }
        for (handle, point) in nodes(in: plot, edges: edges) {
            let radius = handle.curve ? 3.4 : 6
            let circle = Path(ellipseIn: CGRect(x: point.x - radius, y: point.y - radius, width: 2 * radius, height: 2 * radius))
            context.fill(circle, with: .color(Color(nsColor: .windowBackgroundColor)))
            context.stroke(circle, with: .color(handle == selected || handle == hover ? accent : line), lineWidth: 1.2)
        }
    }
}
