import SwiftUI

struct TimelineSidechainResponse: View {
    private struct Mapping: Equatable {
        let lower: Double
        let upper: Double
        let amplitude: Bool
        let invert: Bool

        init(_ settings: [String: TimelineEffectValue]) {
            lower = settings["lower_db"]?.number ?? -36
            upper = settings["upper_db"]?.number ?? -6
            amplitude = settings["curve"]?.choice == "amplitude"
            invert = settings["invert"]?.flag == true
        }

        func input(at position: Double) -> Double { lower + position * (upper - lower) }
    }

    private struct Marker {
        // Follow the input along the curve and keep the measured output's offset from it.
        let start: CGPoint
        let target: CGPoint
        let time: Date

        func position(at now: Date) -> CGPoint {
            let elapsed = now.timeIntervalSince(time)
            guard elapsed >= 0, elapsed < 0.3 else { return target }
            let remaining = exp(-elapsed / 0.035)
            return CGPoint(x: target.x + (start.x - target.x) * remaining,
                           y: target.y + (start.y - target.y) * remaining)
        }

        func settled(at now: Date) -> Bool {
            let point = position(at: now)
            return hypot(point.x - target.x, point.y - target.y) < 0.0004
        }
    }

    let route: UUID
    let source: UUID
    let settings: [String: TimelineEffectValue]
    let accent: Color
    let background: Color
    let playback: TimelinePlayback
    let live: Bool

    @State private var visible = false
    @State private var reading: TimelinePlayback.SidechainReading?
    @State private var samples: [Double] = []
    @State private var marker: Marker?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var mapping: Mapping { .init(settings) }
    private var monitoring: Bool { visible && live }
    private var readouts: [(String, String)] {
        let live = monitoring ? reading : nil
        return [
            ("Input", live.map { format($0.input, digits: 1) + " dBFS" } ?? "—"),
            ("Value", live.map { format($0.value, digits: 3) } ?? "—"),
            ("Peak Input", live.map { format($0.peakInput, digits: 1) + " dBFS" } ?? "—"),
            ("Peak Value", live.map { format($0.peakValue, digits: 3) } ?? "—"),
        ]
    }

    var body: some View {
        Canvas { context, size in draw(in: context, plot: plotRect(size)) }
            .overlay(alignment: .top) {
                HStack(spacing: 0) {
                    ForEach(readouts, id: \.0) { title, value in
                        readout(title, value: value)
                    }
                }
                .padding(.top, 8)
            }
            .overlay {
                if monitoring, let marker {
                    GeometryReader { geometry in
                        let plot = plotRect(geometry.size)
                        SwiftUI.TimelineView(.animation(paused: marker.start == marker.target)) { frame in
                            let current = marker.position(at: frame.date)
                            let value = min(1, max(0, mappedValue(at: current.x) + current.y))
                            Circle().fill(accent).frame(width: 5, height: 5)
                                .position(x: plot.minX + current.x * plot.width, y: plot.maxY - value * plot.height)
                        }
                    }
                    .allowsHitTesting(false)
                }
            }
            .background(background, in: .rect(cornerRadius: 2))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Sidechain response")
            .accessibilityValue(readouts.map { "\($0) \($1)" }.joined(separator: ", "))
            .help("Input range: \(format(mapping.lower, digits: 1)) to \(format(mapping.upper, digits: 1)) dBFS")
            .onChange(of: settings, initial: true) { previous, _ in
                let next = mapping
                if samples.isEmpty || Mapping(previous) != next {
                    samples = TimelinePlayback.sidechainCurve(lower: next.lower, upper: next.upper,
                                                               amplitude: next.amplitude, invert: next.invert)
                }
                updateMarker(reading, reset: true)
            }
            .onChange(of: reading) { previous, current in
                if previous?.input != current?.input || previous?.value != current?.value {
                    updateMarker(current)
                }
            }
            .onScrollVisibilityChange(threshold: 0.1) { visible = $0 }
            .task(id: monitoring) {
                reading = nil
                marker = nil
                guard monitoring else { return }
                playback.monitorSidechain(route, source: source, enabled: true)
                defer { playback.monitorSidechain(route, source: source, enabled: false) }
                while !Task.isCancelled {
                    let current = playback.sidechainReading(route, source: source)
                    if reading != current {
                        reading = current
                    } else if let marker, marker.start != marker.target, marker.settled(at: .now) {
                        self.marker = .init(start: marker.target, target: marker.target, time: .now)
                    }
                    try? await Task.sleep(for: .milliseconds(33))
                }
            }
    }

    private func readout(_ title: String, value: String) -> some View {
        VStack(spacing: 4) {
            Text(title).font(.system(size: 11)).foregroundStyle(.secondary)
            Text(value).font(.system(size: 9).monospacedDigit()).lineLimit(1)
        }
        .frame(maxWidth: .infinity)
    }

    private func plotRect(_ size: CGSize) -> CGRect {
        CGRect(x: 24, y: 50, width: max(0, size.width - 48), height: max(0, size.height - 68))
    }

    private func draw(in context: GraphicsContext, plot: CGRect) {
        var grid = Path()
        for index in 0...4 {
            let fraction = Double(index) / 4
            let x = plot.minX + fraction * plot.width
            let y = plot.maxY - fraction * plot.height
            grid.move(to: CGPoint(x: x, y: plot.minY))
            grid.addLine(to: CGPoint(x: x, y: plot.maxY))
            grid.move(to: CGPoint(x: plot.minX, y: y))
            grid.addLine(to: CGPoint(x: plot.maxX, y: y))
            if index.isMultiple(of: 2) {
                let label = Text(format(mapping.input(at: fraction), digits: 1)).font(.system(size: 9)).foregroundStyle(.secondary)
                context.draw(label, at: CGPoint(x: x, y: plot.maxY + 3), anchor: .top)
                let value = Text(format(fraction, digits: 1)).font(.system(size: 9)).foregroundStyle(.secondary)
                context.draw(value, at: CGPoint(x: plot.minX - 4, y: y), anchor: .trailing)
            }
        }
        context.stroke(grid, with: .color(.secondary.opacity(0.16)), lineWidth: 1)
        let reference = Path { path in
            path.move(to: CGPoint(x: plot.minX, y: plot.maxY))
            path.addLine(to: CGPoint(x: plot.maxX, y: plot.minY))
        }
        context.stroke(reference, with: .color(.secondary.opacity(0.2)), lineWidth: 1)
        let curve = Path { path in
            for (index, value) in samples.enumerated() {
                let x = plot.minX + Double(index) / Double(samples.count - 1) * plot.width
                let point = CGPoint(x: x, y: plot.maxY - value * plot.height)
                if index == 0 { path.move(to: point) } else { path.addLine(to: point) }
            }
        }
        context.stroke(curve, with: .color(.secondary), lineWidth: 1.5)
    }

    private func mappedValue(at position: Double) -> Double {
        guard samples.count > 1 else { return 0 }
        let offset = min(1, max(0, position)) * Double(samples.count - 1)
        let index = min(Int(offset), samples.count - 2)
        return samples[index] + (samples[index + 1] - samples[index]) * (offset - Double(index))
    }

    private func updateMarker(_ reading: TimelinePlayback.SidechainReading?, reset: Bool = false) {
        guard let reading, mapping.lower < mapping.upper else { marker = nil; return }
        let x = min(1, max(0, (reading.input - mapping.lower) / (mapping.upper - mapping.lower)))
        let target = CGPoint(x: x, y: min(1, max(0, reading.value)) - mappedValue(at: x))
        let now = Date.now
        let start = reset || reduceMotion ? target : marker?.position(at: now) ?? target
        marker = .init(start: start, target: target, time: now)
    }

    private func format(_ value: Double, digits: Int) -> String {
        value.formatted(.number.grouping(.never).precision(.fractionLength(digits)))
    }
}
