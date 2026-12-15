import SwiftUI

struct TimelineMemoryDetails: View {
    let playback: TimelinePlayback
    @Environment(\.dismiss) private var dismiss
    @State private var details: TimelinePlayback.MemoryDetails?
    @State private var loading = true

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Memory Details").font(.headline)
            if let details {
                ScrollView {
                    report(details).textSelection(.enabled)
                }
                .frame(maxHeight: 370)
            } else if loading {
                ProgressView("Reading memory estimates…").controlSize(.small)
            } else {
                Text("Memory details are unavailable.").foregroundStyle(.secondary)
            }
            HStack {
                Spacer()
                Button("Close") { dismiss() }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
        .frame(width: 438)
        .task {
            details = await playback.memoryDetails()
            loading = false
        }
        .onExitCommand { dismiss() }
    }

    private func report(_ details: TimelinePlayback.MemoryDetails) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            LabeledContent("Seek cache", value: "\(details.profile), up to \(size(details.checkpointLimit))")
            LabeledContent("Live session model", value: size(details.modelBytes))
            LabeledContent("Shared audio and scratch", value: "\(size(details.audioBytes)) / \(size(details.audioLimit))")
            LabeledContent("Current and saved history", value: size(details.historyModelBytes))
            LabeledContent("Undo and redo models", value: size(details.retainedModelBytes))
            LabeledContent("Undo and redo audio", value: size(details.retainedAudioBytes))
            if let playback = details.performance {
                Divider()
                LabeledContent("Output renderers", value: size(playback.outputBytes))
                LabeledContent("Maximum activation time", value: playback.activationMs.formatted(.number.precision(.fractionLength(1))) + " ms")
                LabeledContent("Preparation model", value: size(playback.modelBytes))
                LabeledContent("Preparation schedule", value: size(playback.scheduleBytes))
                LabeledContent("Preparation DSP", value: size(playback.dspBytes))
                LabeledContent("Checkpoints", value: "\(playback.checkpoints) / \(size(playback.checkpointBytes))")
                LabeledContent("Warm cursor", value: size(playback.warmCursorBytes))
                LabeledContent("Parallel preparation", value: size(playback.parallelBytes))
            }
            Text("Estimates exclude allocator, native-library, and GPU overhead.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func size(_ bytes: UInt64) -> String {
        (Double(bytes) / 1_048_576).formatted(.number.precision(.fractionLength(1))) + " MiB"
    }
}
