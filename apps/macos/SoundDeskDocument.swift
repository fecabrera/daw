#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI
import UniformTypeIdentifiers

struct SeparationModels: Encodable, Sendable {
    var cpu: String?
    var coreml: String?

    var configured: Bool { timeline_audio_separation_available() && (cpu != nil || coreml != nil) }

    struct ModelInfo: Decodable, Sendable {
        let stems: String?
        let count: Int?
        let bytes: UInt64?
        let error: String?
    }

    final class Validation: @unchecked Sendable {
        let pointer: OpaquePointer = timeline_audio_separation_validation_new()
        deinit { timeline_audio_separation_validation_free(pointer) }
        func cancel() { timeline_audio_separation_validation_cancel(pointer) }
    }

    static func validate(_ path: String, coreml: Bool, validation: Validation) async throws -> ModelInfo {
        try await Task.detached(priority: .userInitiated) {
            let info = try path.withCString { path in
                guard let result = timeline_audio_validate_separation_model(path, coreml, validation.pointer) else {
                    throw CocoaError(.fileReadCorruptFile)
                }
                defer { timeline_audio_free_string(result) }
                return try JSONDecoder().decode(ModelInfo.self, from: Data(bytes: result, count: strlen(result)))
            }
            if let error = info.error { throw AudioPreferences.Error(message: error) }
            return info
        }.value
    }
}

struct SoundDeskDocumentRequest: Encodable {
    enum Operation: String, Encodable {
        case settings, save, saveAs = "save_as", export, collect, cleanup, separate, beatSample = "beat_sample", layerSample = "layer_sample"
    }

    let operation: Operation
    var name: String?
    var quality: ProjectQuality?
    var integrated: Bool?
    var parent: String?
    var path: String?
    var overwrite: Bool?
    var display: SoundDeskProject.Display?
    var options: ExportOptions?
    var clip: UUID?
    var models: SeparationModels?
    var subtrack: UUID?
    var track: UUID?
    var layer: UUID?
    var replaceSource: Bool?
}

struct SoundDeskDocumentReply: Decodable, Sendable {
    var project: SoundDeskProject?
    let saved: Bool?
    let folder: String?
    let processingChanged: Bool?
    var tracksChanged: Bool? = nil
    var waveformsChanged: Bool? = nil
    var warnings: [String]? = nil
    var stemNames: [String]? = nil
    var sourceStatus: String? = nil
    let message: String?
    let error: String?
}

struct SourceProgress: Decodable, Equatable {
    enum Phase: String, Decodable { case checking, validating, copying, verifying, saving }

    let phase: Phase
    let filesCopied: UInt64?
    let totalFiles: UInt64?
    let copiedBytes: UInt64?
    let totalCopyBytes: UInt64?

    var copyFraction: Double? {
        guard phase == .copying, let copiedBytes, let totalCopyBytes, totalCopyBytes > 0 else { return nil }
        return min(1, Double(copiedBytes) / Double(totalCopyBytes))
    }

    func message(collecting: Bool) -> String {
        let phaseText = switch phase {
        case .checking: collecting ? "Checking project sources…" : "Checking for unused project sources…"
        case .validating: "Checking source revisions…"
        case .copying: "Copying project sources…"
        case .verifying: "Verifying sources…"
        case .saving: "Saving collected project…"
        }
        guard let filesCopied, let totalFiles, let copiedBytes, let totalCopyBytes else { return phaseText }
        return "\(phaseText) \(filesCopied) of \(totalFiles) files · \(copiedBytes) of \(totalCopyBytes) bytes"
    }
}

@MainActor @Observable
final class SourceReport: Identifiable {
    let collecting: Bool
    var progress: SourceProgress?
    var cancelling = false
    var error: String?

    init(collecting: Bool) { self.collecting = collecting }

    var title: String { collecting ? "Collect Project Sources" : "Clean Up Project Sources" }

    var message: String {
        if cancelling { return collecting ? "Cancelling source collection…" : "Cancelling source cleanup…" }
        return progress?.message(collecting: collecting)
            ?? (collecting ? "Checking project sources…" : "Checking for unused project sources…")
    }
}

struct SourceStatus: View {
    let report: SourceReport
    let cancel: () -> Void
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(report.title).font(.headline)
                .padding(20)
            if let error = report.error {
                ScrollView {
                    Text(error).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding([.horizontal, .bottom], 20)
                .frame(height: 168)
            } else {
                VStack(spacing: 8) {
                    if let fraction = report.progress?.copyFraction, !report.cancelling {
                        ProgressView(value: fraction)
                    } else {
                        ProgressView().progressViewStyle(.circular)
                    }
                    Text(report.message).font(.callout).foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                }
                .accessibilityElement(children: .combine)
                .padding([.horizontal, .bottom], 20)
                .frame(maxWidth: .infinity)
            }
            Divider()
            Group {
                if report.error != nil {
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
        .frame(width: 490)
        .onExitCommand {
            if report.error != nil { close() }
            else if !report.cancelling { cancel() }
        }
        .interactiveDismissDisabled(report.error == nil)
    }
}

struct SoundDeskDocumentUpdate: Identifiable {
    let id = UUID()
    let reply: SoundDeskDocumentReply
}

@MainActor
final class DisplaySnapshot {
    var display: SoundDeskProject.Display?
    let exportSelection = ExportSelectionSource()
#if WORKFLOW_EVIDENCE
    var workflowStage = "Launch"
    var workflowDropSpace: Result<Void, Error>?
    var workflowSelection = TimelineClipMarquee.Selection(ids: [], primary: nil)
    var workflowClipSelection: Set<UUID> { workflowSelection.ids }
    var workflowHighlightedClips: Set<UUID> = []
    struct ClipOptions: Equatable {
        let editor: Bool
        let focus: UUID?
        let targets: [UUID]
        let editable: Bool
    }
    var workflowClipOptions: ClipOptions?
    var workflowDraggingClip = false
    var workflowMarqueeWidth: CGFloat?
    var workflowMasterSelected = false
    struct TempoTargets: Equatable {
        let point: CGPoint
        let space: CGPoint
        let insertion: CGPoint
        let frame: UInt64
    }
    var workflowTempoTargets: TempoTargets?
    struct TempoPresentation: Equatable {
        struct Point: Equatable {
            let id: UUID?
            let frame: UInt64
            let bpm: Double
        }
        let points: [Point]
        let pending: Bool
    }
    var workflowTempoPresentation: TempoPresentation?
    var workflowHoldTempoReply = false
    var workflowTempoHover: String?
    var workflowTempoCopyPreview = false
    var workflowTempoDropBPM: Double?
    var workflowTempoContactPulses = 0
    var workflowTimelineSelectionPoints: [String: CGPoint] = [:]
    var workflowTimelineSelectionHeaders: [SoundDeskProject.Row.ID: CGPoint] = [:]
    var workflowFixture: String?
    var workflowAppliedScenario: SoundDeskWorkflowScenario?
    var workflowCanEditTracks = false
    struct GutterEdit {
        let fixture: String?
        let stage: TimelineGroupGutterStage
        let error: String?
    }
    var workflowGutterEdit: GutterEdit?
    var workflowSubtrackRenameState = "No rename requested."
    var workflowTimelineRenameRevealedRow = false
    var workflowUnitDeletes = 0
    var workflowEditorClip: UUID?
    var workflowSamplerDropFrame: CGRect = .null
    var workflowEffectsRow: SoundDeskProject.Row.ID?
    struct EffectsLaneState: Equatable {
        let name: String?
        let effects: [UUID]
        let editable: Bool
    }
    var workflowEffectsLane: EffectsLaneState?
    var workflowEffectSelection: Set<UUID> = []
    var workflowMIDINoteSelection: Set<UUID> = []
    var workflowMIDIDeleteReady = false
    var workflowMIDINotePoints: [UUID: CGPoint] = [:]
    var workflowMIDINoteClicks = 0
    var workflowMIDIDeleted: Set<UUID> = []
    var workflowInputMonitors: Set<UUID> = []
    struct EditorRulerReading: Equatable {
        let label: String
        let width: CGFloat
        let offset: CGFloat
        let framesPerPoint: Double
    }
    var workflowEditorRuler: EditorRulerReading?
    var workflowFitClipButton: CGPoint?
    var workflowEditorKind: String?
    var workflowBeatOffsetY: CGFloat?
    var workflowComponentDrop: Result<Void, Error>?
    var workflowComponentCapture: (window: NSWindow, requireKey: () async throws -> Void,
                                   click: (CGPoint) throws -> Void, save: (String) async throws -> Void)?
    var workflowTrackHeader: (request: UUID, frame: CGRect)?
    struct TrackKeyboardState: Equatable {
        var selection: Set<SoundDeskProject.Row.ID> = []
        var navigationOwner: SoundDeskProject.Row.ID?
    }
    var workflowTrackKeyboard = TrackKeyboardState()
    var workflowTrackArrowCount = 0
#endif
}

struct ProjectQuality: Encodable {
    static let rates = SoundDeskDefaults.shared.sampleRates
    static let buffers = SoundDeskDefaults.shared.bufferSizes
    static let formats = ["i8", "i16", "i24", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64"]

    var sampleRateHz: UInt32
    var bufferSizeFrames: UInt32
    var outputSampleFormat: String

    init(project: SoundDeskProject) {
        sampleRateHz = project.sampleRateHz
        bufferSizeFrames = project.bufferSizeFrames ?? SoundDeskDefaults.shared.audioQuality.bufferSizeFrames
        outputSampleFormat = project.outputSampleFormat ?? SoundDeskDefaults.shared.audioQuality.outputSampleFormat
    }

    static func rateLabel(_ rate: UInt32) -> String {
        "\((Double(rate) / 1000).formatted(.number.precision(.fractionLength(0...1)))) kHz"
    }

    static func formatLabel(_ format: String) -> String {
        let width = format.dropFirst()
        switch format.first {
        case "u": return "\(width)-bit unsigned integer"
        case "i": return "\(width)-bit signed integer"
        default: return "\(width)-bit float"
        }
    }
}

struct ProjectSettingsDialog: View {
#if os(iOS)
    private let fittedSheet = true
#else
    private let fittedSheet = false
#endif
    let location: URL?
    let frameTint: Color?
    let apply: (SoundDeskDocumentRequest) -> Void
    let cancel: () -> Void
    @State private var name: String
    @State private var quality: ProjectQuality
    @State private var integrated: Bool

    init(project: SoundDeskProject, location: URL?, frameTint: Color?, apply: @escaping (SoundDeskDocumentRequest) -> Void,
         cancel: @escaping () -> Void) {
        self.apply = apply
        self.cancel = cancel
        self.location = location
        self.frameTint = frameTint
        _name = State(initialValue: project.name)
        _quality = State(initialValue: .init(project: project))
        _integrated = State(initialValue: project.stretchEngine?.id == "timestretch")
    }

    var body: some View {
        let normalized = name.trimmingCharacters(in: .whitespacesAndNewlines)
        SoundDeskDocumentDialog(title: "Project Settings",
                               action: "Apply", cancel: cancel, frameTint: frameTint,
                               fittedSheet: fittedSheet,
                               enabled: !normalized.isEmpty && !name.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
                               submit: { apply(.init(operation: .settings, name: normalized, quality: quality, integrated: integrated)) }) {
            Form {
                Section("Project") {
                    TextField("Name", text: $name)
                        .accessibilityLabel("Project name")
                    LabeledContent("Location") {
                        Text(location.map { ($0.path as NSString).abbreviatingWithTildeInPath } ?? "Unsaved project")
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                            .textSelection(.enabled)
                            .accessibilityValue(location?.path ?? "Unsaved project")
                    }
                }
                Section("Audio") {
                    audioSettings
                }
                .tint(.primary)
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)
            .frame(height: fittedSheet ? 480 : 420)
        }
    }

    private var audioSettings: some View {
        Group {
            Picker("Sample rate", selection: $quality.sampleRateHz) {
                ForEach(ProjectQuality.rates, id: \.self) { Text(ProjectQuality.rateLabel($0)).tag($0) }
            }
            Picker("Output bit depth", selection: $quality.outputSampleFormat) {
                ForEach(ProjectQuality.formats, id: \.self) { Text(ProjectQuality.formatLabel($0)).tag($0) }
            }
            Picker("Buffer size", selection: $quality.bufferSizeFrames) {
                ForEach(ProjectQuality.buffers, id: \.self) { Text("\($0) samples").tag($0) }
            }
            LabeledContent("Buffer duration") {
                Text("\(Double(quality.bufferSizeFrames) * 1000 / Double(quality.sampleRateHz), specifier: "%.1f") ms")
                    .foregroundStyle(.secondary)
            }
            Picker("Time stretch engine", selection: $integrated) {
                Text("Rubber Band").tag(false)
                Text("Integrated (experimental)").tag(true)
            }
        }
    }
}

// The File menu only needs availability. Read the latest bounds when the dialog opens.
@MainActor @Observable
final class ExportSelectionSource {
    @ObservationIgnored private(set) var selection: ExportSelection?
    private(set) var available = false

    func update(_ value: ExportSelection?) {
        selection = value
        let enabled = value != nil
        if available != enabled { available = enabled }
    }
}

struct ExportSelection: Equatable {
    var loop: Range<UInt64>?
    var time: Range<UInt64>?
    var clips: Set<UUID> = []

    func bounds(in project: SoundDeskProject) -> ExportBounds {
        if let range = [loop, time].compactMap({ $0 }).first(where: { !$0.isEmpty }) {
            return .init(startFrame: range.lowerBound, endFrame: range.upperBound)
        }
        var start = UInt64.max
        var end: UInt64 = 0
        for clip in project.tracks.lazy.flatMap(\.clips) where clips.contains(clip.id) {
            start = min(start, clip.startFrame)
            end = max(end, clip.endFrame)
        }
        return start < end ? .init(startFrame: start, endFrame: end)
            : .init(startFrame: 0, endFrame: project.lastFrame)
    }
}

struct ExportBounds: Encodable, Equatable {
    var startFrame: UInt64
    var endFrame: UInt64

    func limits(start: Bool, projectEnd: UInt64) -> ClosedRange<UInt64> {
        if start { return 0...(endFrame == 0 ? 0 : endFrame - 1) }
        let upper = max(projectEnd, endFrame)
        return (startFrame < upper ? startFrame + 1 : upper)...upper
    }
}

struct ExportSettings {
    typealias Format = SoundDeskDefaults.ExportFormat

    var format = SoundDeskDefaults.shared.exportFormat
    var wavEncoding = SoundDeskDefaults.shared.wavEncoding
    var mp3Bitrate = SoundDeskDefaults.shared.mp3Bitrate
    var aacBitrate = SoundDeskDefaults.shared.aacBitrate
    var sampleRateHz = SoundDeskDefaults.shared.exportSampleRate
    var mono = SoundDeskDefaults.shared.exportMono
    var includeTail = SoundDeskDefaults.shared.exportIncludeTail

    var rates: [UInt32] { SoundDeskDefaults.shared.exportRates[format.rawValue]! }

    func outputRate(_ projectRate: UInt32) -> UInt32 {
        format.rawValue.withCString { timeline_audio_export_sample_rate($0, projectRate, sampleRateHz ?? 0) }
    }

    func options(bounds: ExportBounds, projectRate: UInt32) -> ExportOptions {
        let quality = switch format {
        case .wav: wavEncoding
        case .mp3: mp3Bitrate
        case .aac: aacBitrate
        }
        return .init(format: format, quality: quality, sampleRateHz: outputRate(projectRate),
                     mono: mono, bounds: bounds, includeTail: includeTail)
    }
}

struct ExportOptions: Encodable {
    let format: ExportSettings.Format
    let quality: UInt32
    let sampleRateHz: UInt32
    let mono: Bool
    let bounds: ExportBounds
    let includeTail: Bool

    var fileType: UTType { UTType(filenameExtension: format.rawValue) ?? .audio }

    var detail: String {
        let codec = switch format {
        case .wav: quality == 32 ? "IEEE float 32-bit" : "PCM \(quality)-bit"
        case .mp3: "MPEG Layer III · \(quality) kbps CBR"
        case .aac: "AAC-LC · \(quality) kbps target"
        }
        return "\(format.title) · \(codec) · \(mono ? "Mono" : "Stereo") · \(ProjectQuality.rateLabel(sampleRateHz))"
    }
}

struct SaveNameDialog: View {
    let complete: (String) -> Void
    let cancel: () -> Void
    @State var name: String

    var body: some View {
        let normalized = name.trimmingCharacters(in: .whitespacesAndNewlines)
        SoundDeskDocumentDialog(title: "Save Project", action: "Save", cancel: cancel,
                               enabled: !normalized.isEmpty, submit: { complete(normalized) }) {
            TextField("Project name", text: $name)
                .textFieldStyle(.roundedBorder)
                .padding()
        }
    }
}

struct SoundDeskDocumentDialog<Content: View>: View {
    let title: String?
    let action: String
    let cancel: () -> Void
    var frameTint: Color? = nil
    var fittedSheet = false
    var enabled = true
    let submit: () -> Void
    @ViewBuilder let content: Content

    @ViewBuilder var body: some View {
#if os(iOS)
        if fittedSheet {
            panel.presentationSizing(.fitted)
                .presentationBackground { panelBackground }
        } else {
            panel.background { panelBackground }
        }
#else
        panel.background { panelBackground }
#endif
    }

    private var panel: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let title {
                Text(title).font(fittedSheet ? .title.bold() : .headline)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.horizontal, 20)
                    .padding(.top, fittedSheet ? 16 : 20)
            }
            content
            HStack {
                Spacer()
                Button("Cancel", role: .cancel, action: cancel)
                    .tint(.primary)
                    .keyboardShortcut(.cancelAction)
                Button(action, action: submit)
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!enabled)
            }
            .padding([.horizontal, .top], 20)
            .padding(.bottom, fittedSheet ? 12 : 20)
        }
        .frame(width: 460)
    }

    @ViewBuilder private var panelBackground: some View {
        if let frameTint {
            FrameSurface(tint: frameTint)
        } else {
            Color.soundDeskWindowBackground
        }
    }
}
