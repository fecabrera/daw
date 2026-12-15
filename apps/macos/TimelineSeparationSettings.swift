import AppKit
import Observation
import SwiftUI
import UniformTypeIdentifiers

@MainActor
@Observable
final class TimelineSeparationPreferences {
    enum Kind: CaseIterable, Identifiable {
        case cpu, coreml
        var id: Self { self }
        var name: String { self == .coreml ? "CoreML model" : "CPU model" }
        var key: String { self == .coreml ? "separationCoreMLModel" : "separationCPUModel" }
    }

    var paths: [Kind: String] = [:]
    var details: [Kind: TimelineSeparationModels.ModelInfo] = [:]
    var checking: Kind?
    var error: String?
    private var validation: TimelineSeparationModels.Validation?
    private var cancelled = false
    private var verified = false

    var models: TimelineSeparationModels {
        .init(cpu: details[.cpu] == nil ? nil : paths[.cpu],
              coreml: details[.coreml] == nil ? nil : paths[.coreml])
    }

    func revalidate() async {
        guard !verified, timeline_audio_separation_available() else { return }
        verified = true
        for kind in Kind.allCases {
            guard let path = UserDefaults.standard.string(forKey: kind.key), !path.isEmpty else { continue }
            paths[kind] = path
            await validate(path, kind: kind)
        }
    }

    func select(_ kind: Kind) async {
        guard checking == nil else { return }
        let panel = NSOpenPanel()
        panel.title = "Choose \(kind.name)"
        panel.allowedContentTypes = [UTType(filenameExtension: "onnx") ?? .data]
        guard await panel.begin() == .OK, let url = panel.url, checking == nil else { return }
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        await validate(url.path, kind: kind)
    }

    func clear(_ kind: Kind) {
        paths[kind] = nil
        details[kind] = nil
        UserDefaults.standard.removeObject(forKey: kind.key)
    }

    func cancel() {
        cancelled = true
        validation?.cancel()
    }

    private func validate(_ path: String, kind: Kind) async {
        guard checking == nil else { return }
        let job = TimelineSeparationModels.Validation()
        validation = job
        checking = kind
        error = nil
        cancelled = false
        defer { checking = nil; validation = nil }
        do {
            let info = try await TimelineSeparationModels.validate(path, coreml: kind == .coreml, validation: job)
            guard !cancelled else { return }
            paths[kind] = path
            details[kind] = info
            UserDefaults.standard.set(path, forKey: kind.key)
        } catch {
            guard !cancelled else { return }
            if paths[kind] == path { clear(kind) }
            self.error = error.localizedDescription
        }
    }
}

struct TimelineSeparationSettings: View {
    let preferences: TimelineSeparationPreferences

    var body: some View {
        Form {
            if timeline_audio_separation_available() {
                Section("HTDemucs models") {
                    ForEach(TimelineSeparationPreferences.Kind.allCases) { kind in
                        model(kind)
                    }
                }
                if let checking = preferences.checking {
                    HStack {
                        ProgressView().controlSize(.small)
                        Text("Validating \(checking.name)…")
                        Spacer()
                        Button("Cancel") { preferences.cancel() }
                    }
                }
                if let error = preferences.error {
                    Text(error).foregroundStyle(.secondary).textSelection(.enabled)
                }
                if preferences.models.cpu != nil, preferences.models.coreml != nil {
                    Text("CoreML is preferred. The CPU model is used if CoreML fails.")
                        .foregroundStyle(.secondary)
                }
            } else {
                Text("Stem separation requires Apple silicon.")
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .tint(.primary)
    }

    private func model(_ kind: TimelineSeparationPreferences.Kind) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            LabeledContent(kind.name) {
                HStack {
                    if let path = preferences.paths[kind] {
                        Text(URL(filePath: path).lastPathComponent).lineLimit(1).help(path)
                    } else {
                        Text("None")
                    }
                    Button("Choose…") { Task { await preferences.select(kind) } }
                    Button("Clear") { preferences.clear(kind) }.disabled(preferences.paths[kind] == nil)
                }
                .disabled(preferences.checking != nil)
            }
            if let info = preferences.details[kind], let stems = info.stems, let count = info.count, let bytes = info.bytes {
                Text("\(count) stems · \(stems) · Stereo · 44.1 kHz · \(bytes.formatted(.byteCount(style: .file)))")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

@Observable
final class TimelineSeparationReport: Identifiable {
    let id = UUID()
    let sampleRate: UInt32
    let expectedStems: String?
    var stemNames: [String] = []
    var warnings: [String] = []
    var error: String?
    var cancelling = false
    var finished = false

    init(sampleRate: UInt32, models: [TimelineSeparationModels.ModelInfo]) {
        self.sampleRate = sampleRate
        let names = Set(models.compactMap(\.stems))
        expectedStems = names.count == 1 ? names.first : nil
    }
}

struct TimelineSeparationStatus: View {
    let report: TimelineSeparationReport
    let progress: () -> Double
    let cancel: () -> Void
    let close: () -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("Stem Separation Status").font(.headline)
                if !report.stemNames.isEmpty {
                    Text("\(report.stemNames.count) stems · \(report.stemNames.map(\.capitalized).joined(separator: ", "))")
                } else if let expected = report.expectedStems {
                    Text(expected)
                }
                Text("HTDemucs · Float32 WAV · Stereo · \(TimelineProjectQuality.rateLabel(report.sampleRate))")
                    .foregroundStyle(.secondary)
                if report.finished {
                    if let error = report.error {
                        Text("Stem separation failed").fontWeight(.semibold)
                        Text(error).textSelection(.enabled)
                    } else {
                        Text(report.stemNames.isEmpty ? "Stem separation cancelled" : "Stem separation complete")
                            .fontWeight(.semibold)
                    }
                    ForEach(Array(report.warnings.enumerated()), id: \.offset) { _, warning in
                        Text(warning).textSelection(.enabled)
                    }
                } else {
                    SwiftUI.TimelineView(.periodic(from: .now, by: 0.15)) { _ in
                        let value = progress()
                        let phase = if report.cancelling { "Cancelling…" }
                        else if value < 0 { "Preparing audio and loading model…" }
                        else if value >= 1 { "Preparing stem tracks…" }
                        else { "Separating audio…" }
                        if value < 0 {
                            TimelineSeparationLoading(phase: phase)
                        } else {
                            ProgressView(phase, value: min(value, 0.99))
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(20)
        }
        .frame(width: 490, height: 220)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            VStack(spacing: 0) {
                Divider()
                Group {
                    if report.finished {
                        Button("Close", action: close)
                            .buttonStyle(.borderedProminent)
                            .keyboardShortcut(.defaultAction)
                    } else {
                        Button("Cancel", role: .cancel, action: cancel)
                            .tint(.primary)
                            .disabled(report.cancelling)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .trailing)
                .padding(12)
            }
        }
        .onExitCommand { if report.finished { close() } else if !report.cancelling { cancel() } }
        .interactiveDismissDisabled(!report.finished)
    }
}

private struct TimelineSeparationLoading: View {
    let phase: String

    var body: some View {
        VStack(alignment: .center, spacing: 6) {
            ProgressView()
                .progressViewStyle(.circular)
                .accessibilityLabel(phase)
            Text(phase)
                .font(.callout)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .accessibilityHidden(true)
        }
        .frame(maxWidth: .infinity, alignment: .center)
    }
}
