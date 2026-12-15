import SwiftUI

struct TimelineNormalizeSheet: View {
    typealias Options = TimelineClipCommandRequest.Normalization

    @State private var measure = Options.Measure.samplePeak
    @State private var target = "-1.0"
    @State private var allowIncrease = true

    let cancel: () -> Void
    let normalize: (Options) -> Void

    private var validTarget: Double? {
        let text = target.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "−", with: "-")
        guard let value = Double(text), (-70...0).contains(value) else { return nil }
        return value
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Normalize gain").font(.headline)
            Form {
                Picker("Measure", selection: $measure) {
                    ForEach(Options.Measure.allCases, id: \.self) { option in
                        Text(option.title).tag(option)
                    }
                }
                .onChange(of: measure) { _, option in target = option.defaultTarget }
                TextField("Target (\(measure.unit))", text: $target)
                Toggle("Allow gain increase", isOn: $allowIncrease)
            }
            HStack {
                Spacer()
                Button("Cancel", action: cancel)
                    .tint(.primary)
                    .keyboardShortcut(.cancelAction)
                Button("Normalize") {
                    if let validTarget {
                        normalize(.init(measure: measure, target: validTarget, allowIncrease: allowIncrease))
                    }
                }
                .buttonStyle(.borderedProminent)
                .disabled(validTarget == nil)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 350)
    }
}
