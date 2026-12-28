import SwiftUI

enum AudioRecording {
    static let tint = Color(red: 0.91, green: 0.27, blue: 0.31)

    struct Channels: Hashable, Encodable {
        var first = 0
        var stereo = false

        var label: String {
            stereo ? "Stereo \(first + 1)–\(first + 2)" : "Mono \(first + 1)"
        }

        static func available(_ count: Int) -> [Self] {
            (0..<count).flatMap { first in
                let mono = Self(first: first)
                return first + 1 < count ? [mono, Self(first: first, stereo: true)] : [mono]
            }
        }
    }

    struct Route: Hashable, Encodable {
        let track: UUID
        let channels: Channels
    }

    struct Request: Encodable {
        let selected: UUID?
        let armed: Set<UUID>
        let inputRoutes: [Route]
        let countInBars: Int
    }

    enum RecoveryAction: String, Encodable {
        case recover, openSaved = "open_saved", discard
    }

    struct Recovery: Decodable, Identifiable, Equatable {
        let id: UUID
        let name: String
        let originalFolder: String?
        let warning: String?
    }

    struct RecoveryReply: Decodable {
        let opened: Bool
        let folder: String?
        let warnings: [String]?
        let error: String?
    }

    struct Reply: Decodable, Sendable {
        var project: SoundDeskProject
        let recovered: Bool
        let folder: String?
    }

    struct Preview: Decodable {
        struct Audio: Decodable {
            let tracks: [AudioRoute]
            let frames: UInt64
            let binFrames: UInt64
            let peaks: [[[Float]]]
        }

        struct AudioRoute: Decodable {
            let track: UUID
            let route: Int

            init(from decoder: Decoder) throws {
                var values = try decoder.unkeyedContainer()
                track = try values.decode(UUID.self)
                route = try values.decode(Int.self)
            }
        }

        struct MIDI: Decodable {
            struct Note: Decodable {
                let start: UInt64
                let end: UInt64
                let pitch: UInt8
                let held: Bool
            }

            let track: UUID
            let active: Bool
            let end: UInt64
            let notes: [Note]
        }

        let start: UInt64
        let audio: Audio?
        let midi: [MIDI]
        let sealedAt: UInt64?
    }
}

// Keep each reading observable on its own. A stopped poll must not publish a
// second clear of the same take or invalidate meters that already show silence.
@MainActor @Observable
final class RecordingReadings {
    private(set) var preview: AudioRecording.Preview?
    private(set) var head: UInt64 = 0
    private(set) var inputPeaks: [UUID: Float] = [:]

    func update(frame: UInt64, preview: AudioRecording.Preview?, inputPeaks: [UUID: Float]) {
        if frame > head { head = frame }
        if let preview { self.preview = preview }
        if self.inputPeaks != inputPeaks { self.inputPeaks = inputPeaks }
    }

    func clear() {
        if preview != nil { preview = nil }
        if head != 0 { head = 0 }
        if !inputPeaks.isEmpty { inputPeaks = [:] }
    }
}

struct RecoveryDialog: View {
    let entries: [AudioRecording.Recovery]
    let busy: Bool
    let error: String?
    let resolve: (UUID, AudioRecording.RecoveryAction) -> Void
    let close: () -> Void

    @State private var selected: UUID?
    private var entry: AudioRecording.Recovery? {
        entries.first { $0.id == selected } ?? entries.first
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Project Recovery").font(.headline)
            if entries.count > 1 {
                Picker("Snapshot", selection: Binding(get: { entry?.id }, set: { selected = $0 })) {
                    ForEach(entries) { snapshot in Text(snapshot.name).tag(Optional(snapshot.id)) }
                }
                .disabled(busy)
            } else if let entry {
                Text("Recover recent edits to \(entry.name)?").fontWeight(.medium)
            }
            Text("Recovery opens a separate working copy. Use Save As to keep the recovered edits.")
                .foregroundStyle(.secondary)
            if let warning = entry?.warning { Text(warning).foregroundStyle(.secondary) }
            if let error { Text(error).foregroundStyle(.red).textSelection(.enabled) }
            if busy { ProgressView("Resolving snapshot…").controlSize(.small) }
            Divider()
            HStack {
                if let entry {
                    Button("Discard Snapshot", role: .destructive) { resolve(entry.id, .discard) }
                }
                Spacer()
                Button("Close", role: .cancel, action: close)
                    .tint(.primary)
                if let entry {
                    if entry.originalFolder != nil {
                        Button("Open Last Saved") { resolve(entry.id, .openSaved) }
                            .tint(.primary)
                    }
                    Button("Recover") { resolve(entry.id, .recover) }
                        .buttonStyle(.borderedProminent)
                        .keyboardShortcut(.defaultAction)
                }
            }
            .disabled(busy)
        }
        .padding(20)
        .frame(minWidth: 480, idealWidth: 530, maxWidth: 570)
        .interactiveDismissDisabled(busy)
    }
}

struct RecordingClip: View {
    let size: CGSize
    let titleHeight: CGFloat
    let sourceOffset: CGFloat
    let firstVisibleFrame: UInt64
    let framesPerPoint: Double
    let audio: AudioRecording.Preview.Audio?
    let route: Int?
    let notes: [AudioRecording.Preview.MIDI.Note]
    let end: UInt64

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Recording")
                .font(.system(size: 10, weight: .semibold))
                .lineLimit(1)
                .padding(.leading, 5)
                .frame(maxWidth: .infinity, minHeight: titleHeight, maxHeight: titleHeight, alignment: .leading)
                .background(AudioRecording.tint.opacity(0.35))
                .opacity(sourceOffset < 1 ? 1 : 0)
            if size.height > titleHeight {
                Canvas { context, size in
                    let path = if let audio, let route, audio.peaks.indices.contains(route) {
                        waveform(audio, route: route, size: size)
                    } else {
                        noteMarks(size: size)
                    }
                    context.stroke(path, with: .color(.primary.opacity(0.8)), lineWidth: 1)
                }
            }
        }
        .frame(width: size.width, height: size.height)
        .background(AudioRecording.tint.opacity(0.23))
        .clipShape(.rect(cornerRadius: 4))
        .overlay { RoundedRectangle(cornerRadius: 4).strokeBorder(AudioRecording.tint, lineWidth: 1) }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func waveform(_ audio: AudioRecording.Preview.Audio, route: Int, size: CGSize) -> Path {
        guard audio.binFrames > 0 else { return Path() }
        let width = Double(audio.binFrames) / framesPerPoint
        let peaks = audio.peaks[route]
        let first = min(peaks.count, Int(sourceOffset / width))
        let last = min(peaks.count, Int((sourceOffset + size.width) / width) + 1)
        let stride = max(1, Int((1 / width).rounded(.up)))
        return Path { path in
            for index in Swift.stride(from: first, to: last, by: stride) {
                var low: Float = 1
                var high: Float = -1
                for pair in peaks[index..<min(last, index + stride)] where pair.count == 2 {
                    low = min(low, pair[0])
                    high = max(high, pair[1])
                }
                let x = max(0, Double(index) * width - sourceOffset)
                path.move(to: CGPoint(x: x, y: size.height * (1 - CGFloat(high)) / 2))
                path.addLine(to: CGPoint(x: x, y: size.height * (1 - CGFloat(low)) / 2))
            }
        }
    }

    private func noteMarks(size: CGSize) -> Path {
        let low = Int(notes.map(\.pitch).min() ?? 60)
        let span = max(12, Int(notes.map(\.pitch).max() ?? 72) - low)
        return Path { path in
            for note in notes where note.start < end {
                let tail = note.held ? end : min(end, note.end)
                guard tail > firstVisibleFrame else { continue }
                let left = Double(note.start > firstVisibleFrame ? note.start - firstVisibleFrame : 0) / framesPerPoint
                guard left < size.width else { continue }
                let right = Double(tail - firstVisibleFrame) / framesPerPoint
                let y = 2 + (size.height - 4) * (1 - Double(Int(note.pitch) - low) / Double(span))
                path.move(to: CGPoint(x: left, y: y))
                path.addLine(to: CGPoint(x: min(size.width, max(left + 1, right)), y: y))
            }
        }
    }
}
