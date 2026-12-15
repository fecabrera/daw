import SwiftUI

enum TimelineBeatValue {
    case pitch, velocity

    var label: String { self == .pitch ? "Trigger pitch" : "Velocity" }
    var range: ClosedRange<UInt8> { self == .pitch ? 0...127 : 1...127 }

    func label(_ value: UInt8) -> String {
        guard self == .pitch else { return String(value) }
        let name = TimelineMIDIPitch.names[Int(value) % 12]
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
              let pitch = TimelineMIDIPitch.names.firstIndex(of: String(letter) + (sharp ? "#" : "")),
              let note = UInt8(exactly: (octave + 1) * 12 + pitch), range.contains(note) else { return nil }
        return note
    }

    func dragged(from value: UInt8, by points: Double) -> UInt8 {
        let lower = Double(range.lowerBound)
        let upper = Double(range.upperBound)
        return UInt8(min(upper, max(lower, Double(value) + (points / 4).rounded())))
    }
}

struct TimelineBeatValueField: View {
    let kind: TimelineBeatValue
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
                    TimelineInlineNameField(label: kind.label, name: kind.label(value), fontSize: 11,
                                            alignment: .center, commitOnBlur: true,
                                            commit: finishText, cancel: { editing = false })
                        .focusedValue(\.timelineTextEditing, true)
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
            TimelineZoomInput(cancelGesture: {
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
