import SwiftUI

enum TimelineRulerMetrics {
    static let height: CGFloat = 44
    static let loopBandHeight: CGFloat = 25
    static let rangeVerticalInset: CGFloat = 2
}

struct TimelineGrid {
    enum Layer {
        case lanes
        case ruler(loopBandHeight: CGFloat)
        case labels(highlight: Range<CGFloat>?)
    }

    let scale: Double
    let offset: CGFloat
    let viewport: CGFloat
    let ticks: [ProjectClock.Tick]
    let palette: SoundDeskTheme.Palette?

    init(clock: ProjectClock, scale: Double, offset: CGFloat, viewport: CGFloat,
         palette: SoundDeskTheme.Palette? = nil, ticks: [ProjectClock.Tick]? = nil) {
        self.scale = scale
        self.offset = offset
        self.viewport = viewport
        self.palette = palette
        self.ticks = ticks ?? clock.ticks(scale: scale, offset: offset, width: viewport)
    }

    func lines(_ layer: Layer) -> some View {
        Canvas { context, size in
            for tick in ticks {
                switch layer {
                case .labels(let highlight):
                    guard let label = tick.label else { continue }
                    let highlighted = highlight?.contains(tick.x + 7) == true
                    let color = highlighted ? palette?.color("text") ?? .primary : palette?.color("time_unit") ?? .secondary
                    context.draw(
                        Text(label).font(.system(.caption, design: .monospaced).weight(.medium))
                            .foregroundStyle(color),
                        at: CGPoint(x: tick.x + 7, y: size.height / 2), anchor: .leading
                    )
                case .lanes, .ruler:
                    let top: CGFloat
                    if case .ruler(let loopBandHeight) = layer, !tick.isBar {
                        if tick.isBeat {
                            top = loopBandHeight
                        } else {
                            top = size.height - (tick.beat.truncatingRemainder(dividingBy: 1) == 0.5 ? 8 : 5)
                        }
                    } else {
                        top = 0
                    }
                    var line = Path()
                    line.move(to: CGPoint(x: tick.x + 0.5, y: top))
                    line.addLine(to: CGPoint(x: tick.x + 0.5, y: size.height))
                    let opacity = tick.isBar ? 0.19 : tick.isBeat ? 0.11 : 0.055
                    let themed = tick.isBar ? palette?.grid : palette?.subdivision
                    context.stroke(line, with: .color(themed ?? .primary.opacity(opacity)), lineWidth: 1)
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
