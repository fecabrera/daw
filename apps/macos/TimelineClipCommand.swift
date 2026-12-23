import SwiftUI

enum TimelineClipCommand: String, Encodable {
    case importAudio = "import_audio"
    case dropAudio = "drop_audio"
    case addPattern = "add_pattern"
    case split, merge, bounce, separate, normalize, reverse, edit, mute, delete

    static let sections: [[Self]] = [
        [.importAudio, .addPattern],
        [.split, .merge, .bounce],
        [.separate, .normalize, .reverse],
        [.edit, .mute, .delete],
    ]

    var shortcut: KeyboardShortcut? {
        switch self {
        case .importAudio: KeyboardShortcut("i", modifiers: [.command, .shift])
        case .split: KeyboardShortcut("t")
        case .merge: KeyboardShortcut("j")
        case .bounce: KeyboardShortcut("b")
        default: nil
        }
    }

    var label: String {
        switch self {
        case .importAudio: "Import clip…"
        case .addPattern: "Add MIDI pattern"
        case .separate: "Separate stems"
        case .mute: "Disable"
        default: rawValue.capitalized
        }
    }

    var preservesSelection: Bool {
        switch self {
        case .normalize, .reverse, .mute, .delete: true
        default: false
        }
    }
}

struct TimelineClipMenuItems: View {
    let context: Bool
    var showReverse = true
    let label: (TimelineClipCommand) -> String
    let enabled: (TimelineClipCommand) -> Bool
    let perform: (TimelineClipCommand) -> Void

    var body: some View {
        let sections = TimelineClipCommand.sections
        let first = context ? 1 : 0
        ForEach(first..<sections.count, id: \.self) { index in
            if index > first { Divider() }
            ForEach(sections[index], id: \.self) { action in
                if action != .reverse || showReverse {
                    Button(label(action)) { perform(action) }
                        .keyboardShortcut(action.shortcut)
                        .disabled(!enabled(action))
                }
            }
        }
    }
}

struct TimelineClipCommandRequest: Encodable, Equatable {
    let action: TimelineClipCommand
    let clips: [UUID]
    let primary: UUID?
    let track: UUID?
    let frame: UInt64
    var path: String?
    var normalization: Normalization?
    var bounceTracks: [UUID]?
    var midiNoteSplit: MIDIPreferences.NoteSplit? = nil

    struct Normalization: Encodable, Equatable {
        enum Measure: String, CaseIterable, Codable, Sendable {
            case samplePeak = "sample_peak"
            case truePeak = "true_peak"
            case integrated

            var title: String {
                switch self {
                case .samplePeak: "Sample peak"
                case .truePeak: "True peak"
                case .integrated: "Integrated loudness"
                }
            }

            var unit: String {
                switch self {
                case .samplePeak: "dBFS"
                case .truePeak: "dBTP"
                case .integrated: "LUFS"
                }
            }

            var defaultTarget: String { String(SoundDeskDefaults.shared.normalizeTargets[rawValue]!) }
        }

        let measure: Measure
        let target: Double
        let allowIncrease: Bool
    }
}

enum TransportCommand {
    case play, stop, loop, record, metronome, countIn, panic
}
