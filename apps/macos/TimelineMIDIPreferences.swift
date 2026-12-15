import Foundation

struct TimelineMIDIPreferences: Codable, Equatable, Sendable {
    var device: String?
    var channel: Int?
    var recordingOffsetMs = 0

    enum NoteSplit: String, CaseIterable, Codable {
        case split
        case preserveFirst = "preserve_first"

        var label: String {
            switch self {
            case .split: "Split into two"
            case .preserveFirst: "Preserve first"
            }
        }
    }

    enum CountIn: Int, CaseIterable {
        case one = 1, two = 2, four = 4

        var label: String { self == .one ? "1 bar" : "\(rawValue) bars" }
    }

    struct Device: Decodable, Identifiable, Equatable {
        let id: String
        let name: String
    }

    struct Status: Decodable, Equatable {
        var devices: [Device] = []
        var connected = false
        var missingDevice: String?
        var error: String?
    }

    struct Reply: Decodable {
        let id: UUID
        let preferences: TimelineMIDIPreferences
        let error: String?
    }

    struct Change: Encodable {
        let id: UUID
        let preferences: TimelineMIDIPreferences
    }
}
