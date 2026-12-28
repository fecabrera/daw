#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct EffectPlot: View, Equatable {
    enum Kind: Hashable {
        case equalizer, crossover, dynamics, transient, loudness

        var range: ClosedRange<Double> {
            switch self {
            case .equalizer: -24...24
            case .crossover: -90...0
            case .loudness: -60...0
            case .dynamics: -72...12
            case .transient: -40...40
            }
        }

        var yTicks: [Int] {
            switch self {
            case .equalizer: [-24, -12, 0, 12, 24]
            case .crossover: [-90, -60, -30, 0]
            case .dynamics: [-72, -60, -48, -36, -24, -12, 0, 12]
            case .transient: Array(stride(from: -40, through: 40, by: 10))
            case .loudness: [-48, -24, 0]
            }
        }

        var xTicks: [(Double, String)] {
            switch self {
            case .equalizer, .crossover:
                return [(20.0, "20"), (100, "100"), (1000, "1k"), (10_000, "10k"), (20_000, "20k")]
                    .map { (EffectPlot.frequencyPosition($0.0), $0.1) }
            case .dynamics:
                return [-72, -24, 0, 12].map { ((Double($0) + 72) / 84, String($0)) }
            case .transient:
                return [(0, "0"), (0.25, "100"), (0.5, "200"), (0.75, "300"), (1, "400 ms")]
            case .loudness: return [(0, "−3 min"), (1, "Now")]
            }
        }
    }

    struct Marker: Equatable {
        let x: Double
        let value: Double
        let name: String
        let enabled: Bool
        var control: EffectPlotControl.ID?
    }

    struct Band: Equatable {
        let start: Double
        let end: Double
        let threshold: Double
        let enabled: Bool
        var thresholdControl: EffectPlotControl.ID?
        var crossoverControl: EffectPlotControl.ID?
    }

    let kind: Kind
    let accent: Color
    var points: [Double?] = []
    var bandCurves: [[Double]] = []
    var monitor: EffectMonitor?
    var band: UUID?
    var shortTermHistory = false
    var markers: [Marker] = []
    var bands: [Band] = []
    var reference: Double?
    var enabled = true
    var dynamicsGeometry: EffectResponse.Dynamics?
    var liveCurve = false
    var controls: [EffectPlotControl] = []
    var draft: EffectPlotDrag?
    var editable = false
    var editPending = false
    var canRemoveBand = false
    var preview: (EffectPlotDrag?) -> Void = { _ in }
    var commit: (EffectPlotDrag) -> Void = { _ in }
    var removeBand: (UUID) -> Void = { _ in }
    var bandActions: EffectPlotBandActions?
    @State private var selected: [EffectPlotControl.ID] = []
    @State private var hovered: EffectPlotControl.ID?
    @State private var marquee: CGRect?

    nonisolated static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.kind == rhs.kind && lhs.accent == rhs.accent && lhs.points == rhs.points
            && lhs.bandCurves == rhs.bandCurves && lhs.monitor === rhs.monitor && lhs.band == rhs.band
            && lhs.shortTermHistory == rhs.shortTermHistory && lhs.markers == rhs.markers
            && lhs.bands == rhs.bands && lhs.reference == rhs.reference && lhs.enabled == rhs.enabled
            && lhs.dynamicsGeometry == rhs.dynamicsGeometry && lhs.liveCurve == rhs.liveCurve && lhs.controls == rhs.controls
            && lhs.draft?.control.id == rhs.draft?.control.id && lhs.draft?.values == rhs.draft?.values
            && lhs.editable == rhs.editable && lhs.editPending == rhs.editPending && lhs.canRemoveBand == rhs.canRemoveBand
            && lhs.bandActions?.enabled == rhs.bandActions?.enabled
    }

    nonisolated static func frequencyPosition(_ hz: Double) -> Double {
        log10(max(20, min(20_000, hz)) / 20) / 3
    }

    var body: some View {
        ZStack {
            grid
            if enabled && (kind == .equalizer || kind == .crossover) {
                EffectSpectrum(monitor: monitor).allowsHitTesting(false)
            }
            SoundDeskLiveView { foreground }
        }
        .overlay {
            if editable && (kind == .equalizer || !controls.isEmpty) {
                GeometryReader { geometry in
                    let chart = Self.plotRect(geometry.size)
                    EffectPlotInput(chart: chart, regions: regions(in: chart), editable: editable,
                                            editPending: editPending, canRemoveBand: canRemoveBand, selected: selected,
                                            select: { selected = $0 }, hover: { hovered = $0 },
                                            preview: preview, commit: commit, removeBand: removeBand,
                                            bandActions: bandActions, marqueePreview: { marquee = $0 })
                }
            }
        }
        .overlay(alignment: .topLeading) {
            if let marquee {
                Rectangle().fill(accent.opacity(0.15))
                    .overlay { Rectangle().strokeBorder(accent, lineWidth: 1) }
                    .frame(width: marquee.width, height: marquee.height)
                    .offset(x: marquee.minX, y: marquee.minY)
                    .allowsHitTesting(false)
            }
        }
        .onChange(of: controls.map(\.id)) { _, ids in
            selected.removeAll { !ids.contains($0) }
        }
        .accessibilityHidden(true)
    }

    private var outputRange: ClosedRange<Double> { (dynamicsGeometry?.minimum ?? kind.range.lowerBound)...kind.range.upperBound }

    private func point(_ x: Double, _ value: Double, in chart: CGRect) -> CGPoint {
        CGPoint(x: chart.minX + x * chart.width, y: chart.maxY - fraction(value, in: outputRange) * chart.height)
    }

    private func center(of marker: Marker, in chart: CGRect) -> CGPoint {
        guard kind == .dynamics, let samples = dynamicsGeometry?.knee, !samples.isEmpty else {
            return point(marker.x, marker.value, in: chart)
        }
        let points = samples.compactMap { sample -> CGPoint? in
            guard sample.count == 2 else { return nil }
            return point((sample[0] + 72) / 84, sample[1], in: chart)
        }
        guard let first = points.first else { return point(marker.x, marker.value, in: chart) }
        let segments = zip(points, points.dropFirst()).map { hypot($1.x - $0.x, $1.y - $0.y) }
        var remaining = segments.reduce(0, +) / 2
        for (index, length) in segments.enumerated() {
            if length > 0 && remaining <= length {
                let a = points[index]
                let b = points[index + 1]
                let t = remaining / length
                return CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t)
            }
            remaining -= length
        }
        return first
    }

    private func regions(in chart: CGRect) -> [EffectPlotRegion] {
        func region(_ id: EffectPlotControl.ID?, _ rect: CGRect) -> EffectPlotRegion? {
            guard let id, let control = controls.first(where: { $0.id == id }) else { return nil }
            return .init(control: control, rect: rect, help: control.help(draft?.control.id == id ? draft?.values ?? control.values : control.values))
        }
        var result = [EffectPlotRegion]()
        for (index, band) in bands.enumerated() {
            let left = chart.minX + band.start * chart.width
            let right = chart.minX + band.end * chart.width
            let inset = min(5, (right - left) * 0.25)
            let y = point(0, band.threshold, in: chart).y
            if let area = region(band.thresholdControl, CGRect(x: left + inset, y: y - 8.5,
                                                               width: right - left - inset * 2, height: 17)) {
                result.append(area)
            }
            if let id = band.crossoverControl, index + 1 < bands.count {
                let next = chart.minX + bands[index + 1].end * chart.width
                let start = max(right - 4, index > 0 ? (left + right) / 2 : chart.minX)
                let end = min(right + 4, index + 2 < bands.count ? (right + next) / 2 : chart.maxX)
                if let area = region(id, CGRect(x: start, y: chart.minY, width: end - start, height: chart.height)) {
                    result.append(area)
                }
            }
        }
        // Keep short threshold segments selectable where their hit area overlaps a crossover.
        result.sort { $0.control.kind == .crossover && $1.control.kind != .crossover }
        result += markers.compactMap { marker in
            let center = center(of: marker, in: chart)
            return region(marker.control, CGRect(x: center.x - 9, y: center.y - 9, width: 18, height: 18))
        }
        return result
    }

    private var grid: some View {
        Canvas(rendersAsynchronously: true) { context, size in
            let plot = Self.plotRect(size)
            let grid = Color.primary.opacity(0.13)
            let bounds = outputRange
            func point(_ x: Double, _ y: Double) -> CGPoint {
                CGPoint(x: plot.minX + x * plot.width, y: plot.maxY - fraction(y, in: bounds) * plot.height)
            }

            context.fill(Path(plot), with: .color(.primary.opacity(0.035)))
            let ticks = kind == .dynamics && bounds.lowerBound < -72
                ? Array(stride(from: Int(bounds.lowerBound), through: 12, by: 12)) : kind.yTicks
            for tick in ticks {
                let start = point(0, Double(tick))
                context.draw(Text(tick.formatted(.number.sign(strategy: .automatic))).font(.system(size: 9))
                    .foregroundStyle(.secondary), at: CGPoint(x: start.x - 4, y: start.y), anchor: .trailing)
                line(context, start, point(1, Double(tick)), color: tick == 0 ? .secondary.opacity(0.55) : grid)
            }
            for (x, text) in kind.xTicks {
                let start = point(x, bounds.lowerBound)
                line(context, start, point(x, bounds.upperBound), color: grid)
                let anchor: UnitPoint = kind == .loudness ? (x == 0 ? .leading : .trailing) : .center
                context.draw(Text(text).font(.system(size: 9)).foregroundStyle(.secondary),
                             at: CGPoint(x: start.x, y: plot.maxY + 8), anchor: anchor)
            }
            if kind == .equalizer || kind == .crossover {
                for frequency in [50.0, 200, 500, 2000, 5000] {
                    let x = Self.frequencyPosition(frequency)
                    line(context, point(x, bounds.lowerBound), point(x, bounds.upperBound), color: grid)
                }
            }
            if let reference {
                line(context, point(0, reference), point(1, reference), color: .secondary)
            }
        }
    }

    private var foreground: some View {
        let dynamics = enabled && kind == .dynamics
            ? (band.map { monitor?.bands?[$0.uuidString.lowercased()] } ?? monitor?.dynamics) : nil
        let eq = enabled && kind == .equalizer && !liveCurve ? monitor?.equalizerResponse : nil
        let curves = eq?.bands ?? bandCurves
        let points = kind == .loudness
            ? (shortTermHistory ? monitor?.loudness?.shortTerm : monitor?.loudness?.momentary) ?? []
            : eq?.points.map(Optional.some) ?? self.points
        let selection = selected
        let hover = hovered
        return Canvas(rendersAsynchronously: !liveCurve) { context, size in
            let plot = Self.plotRect(size)
            let ink = enabled ? accent : .secondary
            let bounds = outputRange
            func point(_ x: Double, _ y: Double) -> CGPoint {
                CGPoint(x: plot.minX + x * plot.width, y: plot.maxY - fraction(y, in: bounds) * plot.height)
            }
            for band in bands {
                let start = point(band.start, bounds.upperBound)
                let end = point(band.end, bounds.lowerBound)
                let color = enabled && band.enabled ? accent : .secondary
                context.fill(Path(CGRect(x: start.x, y: start.y, width: max(0, end.x - start.x), height: plot.height)),
                             with: .color(color.opacity(0.08)))
                let crossover = band.crossoverControl.map(selection.contains) ?? false
                let threshold = band.thresholdControl.map(selection.contains) ?? false
                let crossoverHover = band.crossoverControl != nil && band.crossoverControl == hover
                let thresholdHover = band.thresholdControl != nil && band.thresholdControl == hover
                if band.crossoverControl != nil {
                    line(context, point(band.end, bounds.upperBound), end,
                         color: crossover ? color.opacity(0.65) : .secondary.opacity(crossoverHover ? 0.8 : 0.3))
                }
                let thresholdColor = threshold ? color : .secondary
                line(context, point(band.start, band.threshold), point(band.end, band.threshold),
                     color: thresholdColor.opacity(threshold ? 0.65 : thresholdHover ? 0.8 : 0.3))
                if band.thresholdControl != nil {
                    handle(context, at: point((band.start + band.end) / 2, band.threshold), name: "",
                           color: thresholdColor, selected: threshold, hovered: thresholdHover)
                }
            }
            if kind == .dynamics {
                line(context, point(0, -72), point(1, 12), color: .secondary.opacity(0.45))
                if let dynamics, enabled {
                    let history = dynamics.history.filter { $0.count == 2 }
                    // The shared monitor stores 200 buckets spanning four seconds.
                    let padding = Array<Double?>(repeating: nil, count: max(0, 200 - history.count))
                    trace(context, padding + history.map { Optional($0[0]) }, point: point,
                          color: .secondary.opacity(0.35), fill: bounds.lowerBound, width: 1)
                    trace(context, padding + history.map {
                        Optional(bounds.upperBound - fraction($0[1], in: 0...24) * 84)
                    }, point: point, color: .orange.opacity(0.6), width: 1)
                }
            }
            for curve in curves {
                trace(context, count: curve.count, sample: { curve[$0] },
                      point: point, color: .secondary.opacity(0.4), width: 1)
            }
            trace(context, points, point: point, color: kind == .equalizer ? .secondary : ink,
                  fill: kind == .transient ? 0 : nil, width: 1.5)
            for marker in markers {
                let selected = marker.control.map(selection.contains) ?? false
                let hovered = marker.control != nil && hover == marker.control
                handle(context, at: center(of: marker, in: plot), name: marker.name,
                       color: marker.enabled && selected ? ink : .secondary, selected: selected, hovered: hovered)
            }
            if let dynamics, dynamics.detector.isFinite, dynamics.detector > 0.001 {
                let db = 20 * log10(dynamics.detector)
                let x = fraction(db, in: kind.range)
                line(context, point(x, db), point(x, db - dynamics.reduction), color: .orange)
                if let output = EffectResponse.Dynamics.plottedOutput(at: x, samples: points, in: bounds) {
                    let dot = point(x, output)
                    context.fill(Path(ellipseIn: CGRect(x: dot.x - 2.5, y: dot.y - 2.5, width: 5, height: 5)),
                                 with: .color(ink))
                }
            }
        }
    }

    private func handle(_ context: GraphicsContext, at center: CGPoint, name: String,
                        color: Color, selected: Bool, hovered: Bool) {
        let radius: CGFloat = selected ? 7.5 : hovered ? 7 : name.isEmpty ? 5.5 : 6.5
        let dot = Path(ellipseIn: CGRect(x: center.x - radius, y: center.y - radius, width: radius * 2, height: radius * 2))
        context.fill(dot, with: .color(Color.controlBackground))
        context.stroke(dot, with: .color(color), lineWidth: hovered || selected ? 1.6 : 1.2)
        context.draw(Text(name).font(.system(size: 8, weight: .medium)).foregroundStyle(color), at: center)
    }

    fileprivate static func plotRect(_ size: CGSize) -> CGRect {
        CGRect(x: 30, y: 10, width: max(1, size.width - 48), height: max(1, size.height - 29))
    }

    nonisolated private func fraction(_ value: Double, in bounds: ClosedRange<Double>) -> Double {
        min(1, max(0, (value - bounds.lowerBound) / (bounds.upperBound - bounds.lowerBound)))
    }

    private func line(_ context: GraphicsContext, _ start: CGPoint, _ end: CGPoint, color: Color) {
        context.stroke(Path { path in
            path.move(to: start)
            path.addLine(to: end)
        }, with: .color(color), lineWidth: 0.75)
    }

    private func trace(_ context: GraphicsContext, _ samples: [Double?], point: (Double, Double) -> CGPoint,
                       color: Color, fill: Double? = nil, width: CGFloat) {
        trace(context, count: samples.count, sample: { samples[$0] }, point: point, color: color, fill: fill, width: width)
    }

    private func trace(_ context: GraphicsContext, count: Int, sample: (Int) -> Double?,
                       point: (Double, Double) -> CGPoint, color: Color, fill: Double? = nil, width: CGFloat) {
        guard count > 1 else { return }
        let last = Double(count - 1)
        var path = Path()
        func draw(_ start: Int, end: Int) {
            guard start < end else { return }
            if let fill {
                var area = path
                area.addLine(to: point(Double(end) / last, fill))
                area.addLine(to: point(Double(start) / last, fill))
                area.closeSubpath()
                context.fill(area, with: .color(color.opacity(0.23)))
            }
            context.stroke(path, with: .color(color), lineWidth: width)
        }

        var start: Int?
        for index in 0..<count {
            guard let value = sample(index), value.isFinite else {
                if let start { draw(start, end: index - 1) }
                start = nil
                continue
            }
            let position = point(Double(index) / last, value)
            if start == nil {
                start = index
                path = Path()
                path.move(to: position)
            } else {
                path.addLine(to: position)
            }
        }
        if let start { draw(start, end: count - 1) }
    }
}

#if os(macOS)
private struct EffectSpectrum: NSViewRepresentable {
    let monitor: EffectMonitor?

    func makeNSView(context: Context) -> SpectrumView {
        SpectrumView(frame: .zero)
    }

    func updateNSView(_ view: SpectrumView, context: Context) {
        view.updateInk(Color.secondary.opacity(0.55).resolve(in: context.environment).cgColor)
        view.bind(to: monitor)
    }

    static func dismantleNSView(_ view: SpectrumView, coordinator: ()) { view.bind(to: nil) }

}
private typealias SpectrumBase = NSView
#else
private struct EffectSpectrum: UIViewRepresentable {
    let monitor: EffectMonitor?
    func makeUIView(context: Context) -> SpectrumView { SpectrumView(frame: .zero) }
    func updateUIView(_ view: SpectrumView, context: Context) {
        view.updateInk(UIColor.secondaryLabel.withAlphaComponent(0.55).cgColor)
        view.bind(to: monitor)
    }
    static func dismantleUIView(_ view: SpectrumView, coordinator: ()) { view.bind(to: nil) }
}
private typealias SpectrumBase = UIView
#endif
private final class SpectrumView: SpectrumBase, EffectSpectrumDisplay {
        private let fill = CAShapeLayer()
        private let stroke = CAShapeLayer()
        private weak var monitor: EffectMonitor?
        private var samples: [Double] = []
        private var plot = CGRect.zero
        // Approximate egui's 35 ms exponential follower over five time constants.
        private let timing = CAMediaTimingFunction(controlPoints: 0.18, 0.906, 0.43, 0.981)

        override init(frame: CGRect) {
            super.init(frame: frame)
#if os(macOS)
            wantsLayer = true
#else
            isUserInteractionEnabled = false
#endif
            stroke.fillColor = nil
            stroke.lineWidth = 1
#if os(macOS)
            layer?.addSublayer(fill)
            layer?.addSublayer(stroke)
#else
            layer.addSublayer(fill)
            layer.addSublayer(stroke)
            layer.setAffineTransform(CGAffineTransform(scaleX: 1, y: -1))
#endif
        }

        required init?(coder: NSCoder) { nil }

#if os(macOS)
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func layout() {
            super.layout()
            layoutSpectrum()
        }
#else
        override func layoutSubviews() {
            super.layoutSubviews()
            layoutSpectrum()
        }
#endif
        private func layoutSpectrum() {
            let rect = EffectPlot.plotRect(bounds.size)
            let resized = CGRect(x: rect.minX, y: bounds.height - rect.maxY, width: rect.width, height: rect.height)
            guard resized != plot else { return }
            plot = resized
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            fill.frame = bounds
            stroke.frame = bounds
            redraw(animated: false)
            CATransaction.commit()
        }

        func bind(to monitor: EffectMonitor?) {
            guard self.monitor !== monitor else { return }
            if self.monitor?.spectrumDisplay === self { self.monitor?.spectrumDisplay = nil }
            self.monitor = monitor
            showSpectrum([])
            monitor?.spectrumDisplay = self
        }

        func updateInk(_ ink: CGColor) {
            guard stroke.strokeColor != ink else { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            stroke.strokeColor = ink
            fill.fillColor = ink.copy(alpha: ink.alpha * 0.23)
            CATransaction.commit()
        }

        func showSpectrum(_ samples: [Double]) {
            guard self.samples != samples else { return }
            let animated = self.samples.count == samples.count && window != nil
            self.samples = samples
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            redraw(animated: animated)
            CATransaction.commit()
        }

        private func redraw(animated: Bool) {
            guard samples.count > 1, !plot.isEmpty else {
                replacePath(nil, on: stroke, animated: false)
                replacePath(nil, on: fill, animated: false)
                return
            }
            let trace = spectrumPath()
            let area = CGMutablePath()
            area.addPath(trace)
            area.addLine(to: CGPoint(x: plot.maxX, y: plot.minY))
            area.addLine(to: CGPoint(x: plot.minX, y: plot.minY))
            area.closeSubpath()
            replacePath(trace, on: stroke, animated: animated)
            replacePath(area, on: fill, animated: animated)
        }

        private func replacePath(_ path: CGPath?, on shape: CAShapeLayer, animated: Bool) {
            let visible = animated ? shape.presentation()?.path ?? shape.path : nil
            shape.removeAnimation(forKey: "spectrum")
            shape.path = path
            guard let visible, let path else { return }
            let animation = CABasicAnimation(keyPath: "path")
            animation.fromValue = visible
            animation.toValue = path
            animation.duration = 0.175
            animation.timingFunction = timing
            animation.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
            shape.add(animation, forKey: "spectrum")
        }

        private func spectrumPath() -> CGPath {
            func y(_ index: Int) -> CGFloat {
                let fraction = min(1, max(0, (samples[index] + 90) / 90))
                return plot.minY + fraction * plot.height
            }

            // Keep the same path topology between readings and pass through every measured bin.
            let count = samples.count
            let step = plot.width / CGFloat(count - 1)
            var previous = y(0)
            var current = y(1)
            var startSlope = current - previous
            let path = CGMutablePath()
            path.move(to: CGPoint(x: plot.minX, y: previous))
            for index in 1..<count {
                let x = plot.minX + CGFloat(index) * step
                let difference = current - previous
                let next = index + 1 < count ? y(index + 1) : current + difference
                let following = next - current
                let endSlope = difference * following > 0 ? 2 * difference * following / (difference + following) : 0
                let lower = min(previous, current)
                let upper = max(previous, current)
                let first = min(upper, max(lower, previous + startSlope / 3))
                let second = min(upper, max(lower, current - endSlope / 3))
                path.addCurve(to: CGPoint(x: x, y: current),
                              control1: CGPoint(x: x - 2 * step / 3, y: first),
                              control2: CGPoint(x: x - step / 3, y: second))
                previous = current
                current = next
                startSlope = endSlope
            }
            return path
        }
    }
