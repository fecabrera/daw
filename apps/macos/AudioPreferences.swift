import Foundation

/// Typed view of the bundled Rust library's defaults.
struct SoundDeskDefaults: Decodable, Sendable {
    enum ExportFormat: String, CaseIterable, Codable, Sendable {
        case wav, mp3, aac
        var title: String { rawValue.uppercased() }
    }

    struct AudioQuality: Decodable, Sendable {
        let sampleRateHz: UInt32
        let bufferSizeFrames: UInt32
        let outputSampleFormat: String
    }

    struct TimelineDisplay: Decodable, Sendable {
        let trackHeight: SoundDeskProject.Display.Height
        let horizontalZoom: Double
        let horizontalScrollSeconds: Double
        let verticalScrollPoints: Double
        let arrangementExpanded: Bool
        let timelineEditorHeightPoints: Double
    }

    let audioQuality: AudioQuality
    let sampleRates: [UInt32]
    let bufferSizes: [UInt32]
    let integratedStretch: Bool
    let seek: TransportPreferences.Seek
    let seekCache: TransportPreferences.Cache
    let countInBars: MIDIPreferences.CountIn
    let countInEnabled: Bool
    let midiNoteSplit: MIDIPreferences.NoteSplit
    let midiDrawVelocity: Int
    let editorAudition: Bool
    let accent: String
    let accentColors: [String: UInt32]
    let pageFrameEnabled: Bool
    let pageFrameWidth: Double
    let pageFrameCorners: Double
    let pageFrameWidthLimits: [Double]
    let pageFrameCornerLimits: [Double]
    var pageFrameWidthRange: ClosedRange<Double> { pageFrameWidthLimits[0]...pageFrameWidthLimits[1] }
    var pageFrameCornerRange: ClosedRange<Double> { pageFrameCornerLimits[0]...pageFrameCornerLimits[1] }
    let mixerFaderHeight: Double
    let exportFormat: ExportFormat
    let wavEncoding: UInt32
    let mp3Bitrate: UInt32
    let aacBitrate: UInt32
    let exportSampleRate: UInt32?
    let exportRates: [String: [UInt32]]
    let exportMono: Bool
    let exportIncludeTail: Bool
    let normalizeMeasure: TimelineClipCommandRequest.Normalization.Measure
    let normalizeTargets: [String: Double]
    let normalizeAllowIncrease: Bool
    let clipChannels: SoundDeskProject.Clip.Channels
    let clipFade: SoundDeskProject.Clip.Fade
    let fadeMidpointPosition: Float
    let timelineDisplay: TimelineDisplay

    static let shared: Self = {
        guard let raw = timeline_audio_application_defaults() else {
            preconditionFailure("The bundled audio library could not provide application defaults.")
        }
        defer { timeline_audio_free_string(raw) }
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        do {
            return try decoder.decode(Self.self, from: Data(bytes: raw, count: strlen(raw)))
        } catch {
            preconditionFailure("Invalid application defaults from the bundled audio library: \(error)")
        }
    }()
}

struct TransportPreferences: Codable, Equatable, Sendable {
    enum Seek: String, CaseIterable, Codable, Sendable {
        case fast, exact

        var help: String {
            switch self {
            case .fast: "Use fresh effects. Play includes held MIDI notes."
            case .exact: "Reconstruct earlier notes and effect history"
            }
        }
    }

    enum Cache: String, CaseIterable, Codable, Sendable {
        case light, balanced, responsive
    }

    enum Stretch: String, CaseIterable, Codable, Sendable {
        case rubberBand, integrated

        var label: String { self == .rubberBand ? "Rubber Band" : "Integrated" }
    }

    var seek = SoundDeskDefaults.shared.seek
    var cache = SoundDeskDefaults.shared.seekCache
    var integrated = SoundDeskDefaults.shared.integratedStretch
}

struct AudioPreferences: Codable, Equatable, Sendable {
    struct Device: Codable, Hashable, Sendable {
        let name: String
        let occurrence: Int

        var label: String {
            occurrence == 0 ? name : "\(name) (\(occurrence + 1))"
        }
    }

    var outputDevice: Device?
    var inputDevice: Device?

    struct Quality: Codable, Equatable, Sendable {
        var sampleRateHz = SoundDeskDefaults.shared.audioQuality.sampleRateHz
        var bufferSizeFrames = SoundDeskDefaults.shared.audioQuality.bufferSizeFrames
    }

    struct Catalog: Decodable, Sendable {
        struct Input: Decodable, Sendable {
            let device: Device
            let channels: Int
        }

        let defaultInput: Device?
        let inputChannels: [Input]
        let outputs: [Device]
        let inputs: [Device]
        let sampleRates: [UInt32]
        let bufferSizes: [UInt32]
        let error: String?

        static func load() async throws -> Self {
            try await Task.detached(priority: .userInitiated) {
                guard let value = timeline_audio_catalog() else {
                    throw CocoaError(.featureUnsupported)
                }
                defer { timeline_audio_free_string(value) }
                let decoder = JSONDecoder()
                decoder.keyDecodingStrategy = .convertFromSnakeCase
                return try decoder.decode(Self.self, from: Data(bytes: value, count: strlen(value)))
            }.value
        }
    }

    struct Error: LocalizedError {
        let message: String
        var errorDescription: String? { message }
    }
}
