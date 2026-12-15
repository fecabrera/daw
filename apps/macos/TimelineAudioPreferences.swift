import Foundation

struct TimelineTransportPreferences: Codable, Equatable, Sendable {
    enum Seek: String, CaseIterable, Codable, Sendable {
        case fast, exact

        var help: String {
            switch self {
            case .fast: "Start at the destination with fresh effects and new note starts"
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

    var seek = Seek.fast
    var cache = Cache.balanced
    var integrated = false
}

struct TimelineAudioPreferences: Codable, Equatable, Sendable {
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
        var sampleRateHz: UInt32 = 48_000
        var bufferSizeFrames: UInt32 = 512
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
