import SwiftUI

struct TimelineFadeGeometry {
    let fade: SoundDeskProject.Clip.Fade
    let left: Bool
    let edge: CGFloat
    let titleHeight: CGFloat
    let bodyHeight: CGFloat
    let pointsPerFrame: Double

    var duration: CGFloat { Double(fade.lengthFrames) * pointsPerFrame }
    var crossfade: Bool { fade.crossfade == true }
    var direction: CGFloat { left == crossfade ? -1 : 1 }
    var handle: CGPoint { CGPoint(x: edge + direction * duration, y: titleHeight + 4) }
    var zero: CGFloat { crossfade ? handle.x : edge }
    var full: CGFloat { crossfade ? edge : handle.x }
    var shape: CGPoint { point(at: CGFloat(fade.midpointPosition ?? SoundDeskDefaults.shared.fadeMidpointPosition)) }

    static func edges(for clip: SoundDeskProject.Clip, titleHeight: CGFloat, height: CGFloat,
                      pointsPerFrame: Double) -> [Self] {
        [
            .init(fade: clip.fades?.fadeIn ?? .standard, left: true, edge: 0,
                  titleHeight: titleHeight, bodyHeight: max(1, height - titleHeight), pointsPerFrame: pointsPerFrame),
            .init(fade: clip.fades?.fadeOut ?? .standard, left: false, edge: Double(clip.lengthFrames) * pointsPerFrame,
                  titleHeight: titleHeight, bodyHeight: max(1, height - titleHeight), pointsPerFrame: pointsPerFrame),
        ]
    }

    func paint(in context: GraphicsContext, offset: CGFloat, viewport: ClosedRange<CGFloat>,
               showCurve: Bool, showHandles: Bool, crossfadeWaveforms: (CGRect) -> Void) {
        let start = offset + min(zero, full)
        let end = offset + max(zero, full)
        guard end >= viewport.lowerBound - 6, start <= viewport.upperBound + 6 else { return }
        if end > start {
            let primary = curvePoints()
            let opposing = crossfade ? curvePoints(opposing: true) : []
            let translation = CGAffineTransform(translationX: offset, y: 0)
            for mask in attenuationMasks(primary: primary, opposing: opposing) {
                context.fill(mask.applying(translation), with: .color(.black.opacity(45.0 / 255)))
            }
            if crossfade {
                crossfadeWaveforms(CGRect(x: start, y: titleHeight, width: end - start, height: bodyHeight))
            }
            if showCurve {
                for points in [primary, opposing] where !points.isEmpty {
                    let curve = Path { $0.addLines(points) }.applying(translation)
                    context.stroke(curve, with: .color(.black.opacity(0.75)), lineWidth: 1)
                }
                for x in crossfade ? [start, end] : [offset + handle.x] {
                    let guide = Path {
                        $0.move(to: CGPoint(x: x, y: titleHeight))
                        $0.addLine(to: CGPoint(x: x, y: titleHeight + bodyHeight))
                    }
                    context.stroke(guide, with: .color(.black.opacity(0.45)), lineWidth: 1)
                }
            }
        }
        if showHandles {
            let handleBox = CGRect(x: offset + handle.x - 3, y: handle.y - 3, width: 6, height: 6)
            let shapeBox = CGRect(x: offset + shape.x - 3, y: shape.y - 3, width: 6, height: 6)
            let marks = duration > 0 ? [Path(handleBox), Path(ellipseIn: shapeBox)] : [Path(handleBox)]
            for mark in marks {
                context.fill(mark, with: .color(.white.opacity(0.16)))
                context.stroke(mark, with: .color(.black.opacity(0.85)), lineWidth: 1)
            }
        }
    }

    func point(at progress: CGFloat, opposing: Bool = false) -> CGPoint {
        let gain = timeline_audio_fade_gain(Float(progress), fade.midpoint, fade.midpointPosition ?? SoundDeskDefaults.shared.fadeMidpointPosition, opposing)
        return CGPoint(x: zero + (full - zero) * progress,
                       y: titleHeight + bodyHeight * CGFloat(1 - gain))
    }

    func curvePoints(opposing: Bool = false) -> [CGPoint] {
        let midpoint = CGFloat(fade.midpointPosition ?? SoundDeskDefaults.shared.fadeMidpointPosition)
        return (0...32).map { index in
            let progress = index <= 16
                ? midpoint * CGFloat(index) / 16
                : midpoint + (1 - midpoint) * CGFloat(index - 16) / 16
            return point(at: progress, opposing: opposing)
        }
    }

    func attenuationMasks(primary: [CGPoint], opposing: [CGPoint]) -> [Path] {
        func mask(_ points: [CGPoint], to edge: CGFloat) -> Path {
            Path { path in
                path.addLines(points)
                path.addLine(to: CGPoint(x: full, y: edge))
                path.addLine(to: CGPoint(x: zero, y: edge))
                path.closeSubpath()
            }
        }
        let upper = mask(primary, to: titleHeight)
        // The owner's curve reaches full gain at the join and silence at the
        // extension edge. The two masks overlap on the extension side.
        return crossfade ? [upper, mask(opposing, to: titleHeight + bodyHeight)] : [upper]
    }
}

struct TimelineCrossfadeLayout: Equatable {
    var leadingExtension: CGFloat = 0
    var trailingExtension: CGFloat = 0
    var leadingOverlap: CGFloat = 0
    var trailingOverlap: CGFloat = 0

    var leadingHeaderOffset: CGFloat { leadingOverlap - leadingExtension }
    var trailingHeaderOffset: CGFloat { trailingExtension - trailingOverlap }

    static func resolve(_ clips: [SoundDeskProject.Clip], pointsPerFrame: Double) -> [UUID: Self] {
        let owners = clips.filter { $0.fades?.fadeIn.crossfade == true || $0.fades?.fadeOut.crossfade == true }
        guard !owners.isEmpty else { return [:] }
        let byStart = Dictionary(grouping: clips, by: \.startFrame)
        let byEnd = Dictionary(grouping: clips, by: \.endFrame)
        var layouts: [UUID: Self] = [:]
        for clip in owners {
            if let fade = clip.fades?.fadeIn, fade.crossfade == true, fade.lengthFrames > 0,
               let neighbor = byEnd[clip.startFrame]?.first(where: { $0.id != clip.id }) {
                let width = Double(fade.lengthFrames) * pointsPerFrame
                layouts[clip.id, default: Self()].leadingExtension = width
                layouts[neighbor.id, default: Self()].trailingOverlap = width
            }
            if let fade = clip.fades?.fadeOut, fade.crossfade == true, fade.lengthFrames > 0,
               let neighbor = byStart[clip.endFrame]?.first(where: { $0.id != clip.id }) {
                let width = Double(fade.lengthFrames) * pointsPerFrame
                layouts[clip.id, default: Self()].trailingExtension = width
                layouts[neighbor.id, default: Self()].leadingOverlap = width
            }
        }
        return layouts
    }
}
