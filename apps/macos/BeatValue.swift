import SwiftUI

enum BeatValue {
    case pitch, velocity

    var label: String { self == .pitch ? "Trigger pitch" : "Velocity" }
    var range: ClosedRange<UInt8> { self == .pitch ? 0...127 : 1...127 }

    func label(_ value: UInt8) -> String {
        guard self == .pitch else { return String(value) }
        let name = MIDIPitch.names[Int(value) % 12]
        let octave = Int(value) / 12 - 1
        return "\(name.prefix(1))\(octave)\(name.dropFirst())"
    }

    func parse(_ text: String) -> UInt8? {
        let entry = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let number = UInt8(entry) { return range.contains(number) ? number : nil }
        guard self == .pitch, let letter = entry.uppercased().first else { return nil }
        let tail = entry.dropFirst().replacingOccurrences(of: "♯", with: "#")
        let sharp = tail.first == "#" || tail.last == "#"
        let octaveText = tail.first == "#" ? tail.dropFirst() : tail.last == "#" ? tail.dropLast() : tail[...]
        guard let octave = Int(octaveText), (-1...9).contains(octave),
              let pitch = MIDIPitch.names.firstIndex(of: String(letter) + (sharp ? "#" : "")),
              let note = UInt8(exactly: (octave + 1) * 12 + pitch), range.contains(note) else { return nil }
        return note
    }

    func dragged(from value: UInt8, by points: Double) -> UInt8 {
        let lower = Double(range.lowerBound)
        let upper = Double(range.upperBound)
        return UInt8(min(upper, max(lower, Double(value) + (points / 4).rounded())))
    }
}

/// Shared by the Beat Editor and the piano roll's velocity lane.
enum VelocityTile {
    static func velocity(at y: CGFloat, in rect: CGRect) -> UInt8 {
        let fraction = min(1, max(0, (rect.maxY - y) / rect.height))
        return UInt8(1 + (126 * fraction).rounded())
    }

    static func paint(_ context: GraphicsContext, rect: CGRect, value: UInt8, accent: Color,
                      luminance: Float, opacity: Double) {
        let height = max(1, ((rect.height - 4) * CGFloat(value) / 127).rounded())
        let inset = min(1, rect.width / 6)
        let bar = CGRect(x: rect.minX + inset, y: rect.maxY - height - 1,
                         width: max(0, rect.width - 2 * inset), height: height)
        let shape = UnevenRoundedRectangle(bottomLeadingRadius: 1, bottomTrailingRadius: 1)
        context.fill(shape.path(in: bar), with: .color(accent.opacity(opacity)))
        if rect.width - 4 >= 28 {
            let color = height >= 11 ? (luminance > 0.18 ? Color.black : .white) : .primary
            let label = Text("\(value)").font(.system(size: 9, weight: .semibold, design: .monospaced))
                .foregroundStyle(color.opacity(opacity))
            context.draw(label, at: CGPoint(x: rect.minX + 3, y: rect.maxY - 2), anchor: .bottomLeading)
        }
    }

    static func exitY(from start: CGPoint, to end: CGPoint, in bounds: CGRect) -> CGFloat? {
        var entry: CGFloat = 0
        var exit: CGFloat = 1
        for (origin, distance, minEdge, maxEdge) in [
            (start.x, end.x - start.x, bounds.minX, bounds.maxX),
            (start.y, end.y - start.y, bounds.minY, bounds.maxY)
        ] {
            if distance == 0 {
                guard (minEdge...maxEdge).contains(origin) else { return nil }
            } else {
                let near = (minEdge - origin) / distance
                let far = (maxEdge - origin) / distance
                entry = max(entry, min(near, far))
                exit = min(exit, max(near, far))
            }
        }
        return entry <= exit ? start.y + (end.y - start.y) * exit : nil
    }
}

struct BeatValueField: View {
    let kind: BeatValue
    let value: UInt8
    let commit: (UInt8) -> Void
    @State private var editing = false
    @State private var dragged: UInt8?
    @State private var dragCancelled = false
    @GestureState private var tracking = false
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        HStack {
            Text(kind.label)
            Spacer(minLength: 8)
            Group {
                if editing {
                    InlineNameField(label: kind.label, name: kind.label(value), fontSize: 11,
                                            alignment: .center, commitOnBlur: true,
                                            commit: finishText, cancel: { editing = false })
                        .focusedValue(\.soundDeskTextEditing, true)
                } else {
                    Button(action: { editing = true }) {
                        Text(kind.label(dragged ?? value))
                            .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(kind.label)
                    .accessibilityValue(kind.label(dragged ?? value))
                    .highPriorityGesture(DragGesture(minimumDistance: 3)
                        .updating($tracking) { _, active, _ in active = true }
                        .onChanged { movement in
                            guard enabled, !dragCancelled else { return }
                            dragged = kind.dragged(from: value, by: movement.translation.width - movement.translation.height)
                        }
                        .onEnded { _ in
                            if enabled, let dragged, dragged != value { commit(dragged) }
                            dragged = nil
                        })
                }
            }
            .monospacedDigit()
            .multilineTextAlignment(.center)
            .frame(width: 48, height: 22)
            .background(.primary.opacity(0.08), in: RoundedRectangle(cornerRadius: 4))
        }
        .background {
            WorkspaceZoomInput(cancelGesture: {
                guard dragged != nil else { return false }
                dragged = nil
                dragCancelled = true
                return true
            }) { _, _ in false }
        }
        .onChange(of: tracking) { _, active in
            if !active {
                dragCancelled = false
                dragged = nil
            }
        }
        .onChange(of: enabled) { _, active in
            if !active {
                editing = false
                dragged = nil
            }
        }
    }

    private func finishText(_ text: String) {
        guard editing else { return }
        editing = false
        if enabled, let next = kind.parse(text), next != value { commit(next) }
    }
}
