import Foundation

struct SoundDeskProject: Decodable, Sendable {
    struct RGB: Codable, Sendable, Equatable {
        let r: UInt8
        let g: UInt8
        let b: UInt8

        static func trackColor(_ index: Int) -> Self {
            let palette: [UInt32] = [
                0xff7043, 0xffa726, 0xffca28, 0xffee58, 0xd4e157, 0x9ccc65, 0x66bb6a, 0x26a69a,
                0x26c6da, 0x29b6f6, 0x42a5f5, 0x5c6bc0, 0x7e57c2, 0xab47bc, 0xec407a, 0xef5350
            ]
            let color = palette[index % palette.count]
            return Self(r: UInt8(truncatingIfNeeded: color >> 16), g: UInt8(truncatingIfNeeded: color >> 8),
                        b: UInt8(truncatingIfNeeded: color))
        }
    }

    struct Mix: Decodable, Sendable {
        let gainDb: Double?
        let pan: Double?
    }

    struct Instrument: Decodable, Sendable {
        var main: Mix? { output.map { .init(gainDb: $0.state["gain_db"]?.number, pan: $0.state["pan"]?.number) } }
        let output: Bus?
        let lfoLane: Bus?
        let envelopeLane: Bus?
        let layers: [Layer]?

        enum CodingKeys: String, CodingKey { case output = "main", lfoLane, envelopeLane, layers }

        struct Bus: Decodable, Sendable {
            let id: UUID?
            let state: [String: EffectValue]

            init(from decoder: Decoder) throws {
                state = try decoder.singleValueContainer().decode([String: EffectValue].self)
                id = try decoder.container(keyedBy: CodingKeys.self).decodeIfPresent(UUID.self, forKey: .id)
            }

            private enum CodingKeys: String, CodingKey { case id }
        }

        struct Layer: Decodable, Identifiable, Sendable {
            let id: UUID
            let name: String
            let oscillators: [IdentifiedUnit]?
            let effects: [Effect]?
            let state: [String: EffectValue]

            init(from decoder: Decoder) throws {
                let fields = try decoder.container(keyedBy: CodingKeys.self)
                id = try fields.decode(UUID.self, forKey: .id)
                name = try fields.decode(String.self, forKey: .name)
                oscillators = try fields.decodeIfPresent([IdentifiedUnit].self, forKey: .oscillators)
                effects = try fields.decodeIfPresent([Effect].self, forKey: .effects)
                state = try decoder.singleValueContainer().decode([String: EffectValue].self)
            }

            private enum CodingKeys: String, CodingKey { case id, name, oscillators, effects }
        }
    }

    struct IdentifiedUnit: Decodable, Sendable {
        let id: UUID
    }

    struct Effect: Decodable, Identifiable, Sendable {
        let id: UUID
        let unit: Unit

        struct Unit: Decodable, Sendable {
            let typeId: String
            let state: [String: EffectValue]

            func displayName(in catalog: [CatalogLibrary.Folder]) -> String {
                catalog.lazy.flatMap(\.entries).first { $0.id == typeId }?.name
                    ?? state["plugin"]?.object?["name"]?.choice ?? typeId
            }

            enum CodingKeys: String, CodingKey { case typeId, state }

            init(from decoder: Decoder) throws {
                let container = try decoder.container(keyedBy: CodingKeys.self)
                typeId = try container.decode(String.self, forKey: .typeId)
                state = (try? container.decode([String: EffectValue].self, forKey: .state)) ?? [:]
            }
        }
    }

    struct Track: Decodable, Identifiable, Sendable {
        var id: UUID
        let name: String
        let kind: String?
        var color: RGB?
        let muted: Bool?
        let soloed: Bool?
        let gainDb: Double?
        let pan: Double?
        var clips: [Clip]
        var groupId: UUID?
        let groupCollapsed: Bool?
        var beat: Beat?
        var instrument: Instrument? = nil
        var effects: [Effect]? = nil
        var sends: [Send]? = nil
        var midiOptions: MIDIInput? = nil

        struct MIDIInput: Codable, Equatable, Sendable {
            enum Monitor: String, Codable, CaseIterable, Sendable {
                case auto, on, off

                var label: String { rawValue.capitalized }
            }

            var inputChannel: Int?
            var monitor: Monitor?
            var root: Int?
            var scale = "major"
            var snap = false
            var mode: Monitor { monitor ?? .auto }
        }

        struct Beat: Decodable, Sendable {
            var id: UUID?
            var subtracks: [Subtrack]

            struct Subtrack: Decodable, Sendable {
                var id: UUID
                let name: String
                let muted: Bool
                let soloed: Bool
                let instrument: Instrument?
                var effects: [Effect]? = nil
                var triggerPitch: UInt8?
                var stops: [UUID]?
            }
        }

        var icon: String {
            switch kind {
            case "midi": "pianokeys"
            case "beat": "square.grid.3x3"
            case "group": "folder"
            case "return": "arrow.turn.up.left"
            default: "waveform"
            }
        }
    }

    struct Send: Decodable, Identifiable, Sendable {
        enum Tap: String, Codable, CaseIterable, Sendable {
            case preFader = "pre_fader"
            case postFader = "post_fader"

            var title: String { self == .preFader ? "Pre-fader" : "Post-fader" }
        }

        let id: UUID
        let returnId: UUID
        let enabled: Bool
        let gainDb: Double
        let tap: Tap
    }

    struct Row: Identifiable {
        struct ID: Hashable, Codable {
            let track: UUID
            var subtrack: UUID?
        }

        let id: ID
        let name: String
        let icon: String
        let depth: Int
        let ancestorColors: [RGB]
        let clips: [Clip]
        let color: RGB?
        let muted: Bool
        let soloed: Bool
        let mix: Mix
        let canArm: Bool
        let canExpand: Bool
    }

    struct Clip: Decodable, Identifiable, Sendable, Equatable {
        var id: UUID
        let assetId: UUID
        let name: String
        var startFrame: UInt64
        let lengthFrames: UInt64
        let sourceOffsetFrame: UInt64?
        let stretch: Stretch?
        let `repeat`: Repeat?
        let color: RGB?
        let muted: Bool?
        let reversed: Bool?
        let gainDb: Double?
        let fades: Fades?
        var transpose: Int? = nil
        var channels: Channels? = nil

        var endFrame: UInt64 { startFrame + lengthFrames }

        var firstCycleFrames: UInt64 {
            guard let cycle = self.repeat, cycle.lengthFrames > 0 else { return lengthFrames }
            return cycle.lengthFrames - (cycle.phaseFrame ?? 0) % cycle.lengthFrames
        }

        struct Stretch: Decodable, Sendable, Equatable {
            let sourceFrames: UInt64
            let outputFrames: UInt64
        }

        struct Repeat: Decodable, Sendable, Equatable {
            let lengthFrames: UInt64
            let phaseFrame: UInt64?
        }

        struct Fade: Codable, Sendable, Equatable {
            var lengthFrames: UInt64 = 0
            var midpoint: Float = 0.5
            var midpointPosition: Float?
            var crossfade: Bool?
        }

        struct Channels: Codable, Sendable, Equatable {
            var left = true
            var right = true
            var inverted = false
            var swapped: Bool? = nil

            var isSwapped: Bool {
                get { swapped ?? false }
                set { swapped = newValue }
            }
        }

        struct Fades: Decodable, Sendable, Equatable {
            let fadeIn: Fade
            let fadeOut: Fade
        }
    }

    struct Asset: Decodable, Sendable {
        let id: UUID
        var name: String? = nil
        var decodedFrameCount: UInt64? = nil
        var source: Source? = nil
        let midiPattern: MIDI?
        let beatPattern: BeatPattern?

        var catalogType: String { midiPattern != nil ? "MIDI" : beatPattern != nil ? "Beats" : "Audio" }

        struct Source: Decodable, Sendable {
            let path: String
        }

        struct MIDI: Decodable, Sendable {
            let notes: [Note]
            let lengthTicks: UInt32?

            struct Note: Codable, Sendable, Identifiable, Equatable {
                let id: UUID
                let startTick: UInt32
                let lengthTicks: UInt32
                let pitch: UInt8
                let velocity: UInt8
            }
        }

        struct BeatPattern: Decodable, Sendable {
            let instrumentId: UUID
            let pattern: Pattern

            struct Pattern: Decodable, Sendable {
                let bars: UInt8
                let resolution: Resolution
                let steps: [Step]
            }

            struct Step: Decodable, Sendable {
                let startTick: UInt32
                let subtrackId: UUID
                let velocity: UInt8
            }

            enum Resolution: String, Codable, Sendable, CaseIterable {
                case quarter, eighth, sixteenth, thirtySecond = "thirty_second"

                var ticks: Int {
                    switch self {
                    case .quarter: 960
                    case .eighth: 480
                    case .sixteenth: 240
                    case .thirtySecond: 120
                    }
                }

                func label(in signature: Signature) -> String {
                    let barTicks = ProjectClock.ticksPerQuarter * 4 / ticks
                    let numerator = max(1, Int(signature.denominator))
                    let denominator = barTicks * max(1, Int(signature.numerator))
                    var divisor = numerator
                    var remainder = denominator
                    while remainder != 0 {
                        (divisor, remainder) = (remainder, divisor % remainder)
                    }
                    let top = numerator / divisor
                    let bottom = denominator / divisor
                    if bottom == 1 { return String(top) }
                    if top <= 999 && bottom <= 999 { return "\(top)/\(bottom)" }
                    return (Double(top) / Double(bottom)).formatted(
                        .number.grouping(.never).precision(.fractionLength(0...4))
                    )
                }
            }
        }
    }

    struct Transport: Decodable, Sendable {
        let playheadFrame: UInt64
        let loop: Loop?

        struct Loop: Decodable, Sendable {
            let enabled: Bool
            let startFrame: UInt64
            let endFrame: UInt64
        }
    }

    struct Signature: Codable, Sendable, Equatable {
        let numerator: UInt16
        let denominator: UInt16

        static let commonTime = Signature(numerator: 4, denominator: 4)

        func hasBeatBoundary(at tick: Int) -> Bool {
            (tick * Int(denominator)).isMultiple(of: ProjectClock.ticksPerQuarter * 4)
        }
    }

    struct Timing: Decodable, Sendable {
        let tempos: [Tempo]?
        let signatures: [Meter]?

        struct Tempo: Decodable, Sendable {
            var id: UUID? = nil
            let startFrame: UInt64
            let bpm: Double
        }

        struct Meter: Decodable, Sendable {
            var id: UUID? = nil
            let startFrame: UInt64
            let signature: Signature
        }
    }

    struct Display: Codable, Equatable, Sendable {
        struct Height: Codable, Equatable, Sendable {
            let value: Double

            init(_ value: Double) { self.value = value }

            init(from decoder: Decoder) throws {
                let container = try decoder.singleValueContainer()
                if let value = try? container.decode(Double.self) {
                    self.value = value
                } else {
                    let name = try container.decode(String.self)
                    switch name {
                    case "compact": value = 1
                    case "regular": value = 2
                    case "large": value = 3
                    default: throw DecodingError.dataCorruptedError(in: container, debugDescription: "Unknown track height")
                    }
                }
            }

            func encode(to encoder: Encoder) throws {
                var container = encoder.singleValueContainer()
                try container.encode(value)
            }
        }

        var trackHeight: Height?
        var horizontalZoom: Double?
        var horizontalScrollSeconds: Double?
        var verticalScrollPoints: Double?
        var arrangementExpanded: Bool?
        var timelineEditorHeightPoints: Double?
        var editorViewports: ProjectEditorViewports?
    }

    struct Marker: Decodable, Sendable {
        var id: UUID? = nil
        let name: String
        let startFrame: UInt64
        let lengthFrames: UInt64?
    }

    let name: String
    var projectId: UUID?
    let display: Display?
    let sampleRateHz: UInt32
    let bufferSizeFrames: UInt32?
    let outputSampleFormat: String?
    let stretchEngine: StretchEngine?
    let tempoBpm: Double?
    let timeSignature: Signature?
    let timing: Timing?
    let master: Master
    let assets: [Asset]
    let markers: [Marker]?
    let tracks: [Track]
    let transport: Transport

    struct Master: Decodable, Sendable {
        let gainDb: Double
        var effects: [Effect]? = nil
    }

    private enum CodingKeys: String, CodingKey {
        case name, projectId, display, sampleRateHz, bufferSizeFrames, outputSampleFormat, stretchEngine, tempoBpm,
             timeSignature, timing, master, assets, markers, tracks, transport
    }

    struct StretchEngine: Decodable, Sendable {
        let id: String
    }

    struct Waveform: Decodable, Equatable, Sendable {
        struct Peak: Decodable, Sendable, Equatable {
            var minimum: Float = 0
            var maximum: Float = 0

            init() {}

            init(from decoder: Decoder) throws {
                var values = try decoder.unkeyedContainer()
                minimum = try values.decode(Float.self)
                maximum = try values.decode(Float.self)
            }
        }

        let frameCount: UInt64
        let channels: [[Peak]]
        var binCount: Int { channels.first?.count ?? 0 }

        func segment(for clip: Clip, localStart: Double = 0, visibleLength: Double? = nil) -> Self? {
            let start = Double(clip.sourceOffsetFrame ?? 0)
            let length = Double(clip.lengthFrames)
            let shown = visibleLength ?? length
            let cycle = clip.repeat.map { Double($0.lengthFrames) } ?? length
            let phase = Double(clip.repeat?.phaseFrame ?? 0)
            let stretch = clip.stretch.map { Double($0.sourceFrames) / Double($0.outputFrames) } ?? 1
            guard frameCount > 0, binCount > 0, cycle > 0, shown > 0, stretch.isFinite, stretch > 0 else { return nil }
            if localStart == 0, visibleLength == nil, start == 0, clip.lengthFrames == frameCount, clip.repeat == nil,
               clip.stretch == nil, clip.reversed != true {
                return self
            }
            let count = max(2, Int(ceil(min(1, shown * stretch / Double(frameCount)) * Double(binCount))))
            let bins = (0..<count).map { index -> Int? in
                let local = floor(localStart + Double(index) * shown / Double(count))
                let remainder = (local + phase).truncatingRemainder(dividingBy: cycle)
                let offset = clip.repeat == nil ? local : remainder < 0 ? remainder + cycle : remainder
                let source = (start + (clip.reversed == true ? cycle - 1 - offset : offset)) * stretch
                guard source >= 0, source < Double(frameCount) else { return nil }
                return min(binCount - 1, Int(source * Double(binCount) / Double(frameCount)))
            }
            return Self(frameCount: frameCount, channels: channels.map { channel in
                bins.map { bin in bin.map { channel[$0] } ?? .init() }
            })
        }
    }

    private(set) var patterns: [UUID: ClipPattern] = [:]
    private(set) var clock = ProjectClock()

    func seconds(_ frame: UInt64) -> Double {
        Double(frame) / Double(sampleRateHz)
    }

    var lastFrame: UInt64 {
        tracks.lazy.flatMap(\.clips).map(\.endFrame).max() ?? 0
    }

    func visibleRows(collapsed: Set<UUID>, in tracks: [Track]? = nil) -> [Row] {
        var branchColors: [UUID: [RGB]] = [:]
        var rows: [Row] = []
        for (index, track) in (tracks ?? self.tracks).enumerated() {
            let ancestors: [RGB]
            if let parent = track.groupId {
                guard let colors = branchColors[parent] else { continue }
                ancestors = colors
            } else {
                ancestors = []
            }
            let subtracks = track.beat?.subtracks ?? []
            let color = track.color ?? RGB.trackColor(index)
            rows.append(Row(
                id: .init(track: track.id), name: track.name, icon: track.icon,
                depth: ancestors.count, ancestorColors: ancestors,
                clips: track.clips, color: color, muted: track.muted == true, soloed: track.soloed == true,
                mix: Mix(gainDb: track.gainDb, pan: track.pan),
                canArm: track.kind == nil || track.kind == "audio" || track.kind == "midi",
                canExpand: track.kind == "group" || !subtracks.isEmpty
            ))
            guard !collapsed.contains(track.id) else { continue }
            let childColors = ancestors + [color]
            if track.kind == "group" {
                branchColors[track.id] = childColors
            }
            for subtrack in subtracks {
                rows.append(Row(
                    id: .init(track: track.id, subtrack: subtrack.id), name: subtrack.name, icon: "waveform",
                    depth: childColors.count, ancestorColors: childColors, clips: [], color: color,
                    muted: subtrack.muted, soloed: subtrack.soloed,
                    mix: subtrack.instrument?.main ?? Mix(gainDb: nil, pan: nil),
                    canArm: false, canExpand: false
                ))
            }
        }
        return rows
    }

    var beatsPerBar: Int { Int(timeSignature?.numerator ?? 4) }

    var initialZoom: Double {
        let value = display?.horizontalZoom ?? 70
        return value.isFinite && value > 0 ? value : 70
    }

    static func load(_ url: URL, manifest: Data? = nil) async throws -> Self {
        try await Task.detached(priority: .userInitiated) {
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            return try decoder.decode(Self.self, from: manifest ?? Data(contentsOf: url)).prepared()
        }.value
    }

    func prepared() throws -> Self {
        var project = self
        let bpm = project.tempoBpm ?? 120
        let signature = project.timeSignature ?? .commonTime
        guard project.sampleRateHz > 0, bpm.isFinite, bpm > 0,
              signature.numerator > 0, signature.denominator > 0,
              (project.timing?.tempos ?? []).allSatisfy({ $0.bpm.isFinite && $0.bpm > 0 }),
              (project.timing?.signatures ?? []).allSatisfy({
                  $0.signature.numerator > 0 && $0.signature.denominator > 0
              }),
              Set(project.tracks.map(\.id)).count == project.tracks.count
        else { throw CocoaError(.fileReadCorruptFile) }
        var clipIDs: Set<UUID> = []
        for track in project.tracks {
            let subtracks = track.beat?.subtracks ?? []
            guard Set(subtracks.map(\.id)).count == subtracks.count else {
                throw CocoaError(.fileReadCorruptFile)
            }
        }
        for clip in project.tracks.lazy.flatMap(\.clips) {
            guard clip.lengthFrames > 0,
                  !clip.startFrame.addingReportingOverflow(clip.lengthFrames).overflow,
                  clipIDs.insert(clip.id).inserted
            else { throw CocoaError(.fileReadCorruptFile) }
        }

        project.clock = ProjectClock(rate: project.sampleRateHz, bpm: bpm, signature: signature, timing: project.timing)
        var beatRows: [UUID: [UUID]] = [:]
        for track in project.tracks {
            if let beat = track.beat, let id = beat.id {
                beatRows[id] = beat.subtracks.map(\.id)
            }
        }
        for asset in project.assets {
            if let midi = asset.midiPattern {
                project.patterns[asset.id] = ClipPattern(midi: midi)
            } else if let beat = asset.beatPattern, let rows = beatRows[beat.instrumentId] {
                project.patterns[asset.id] = ClipPattern(beat: beat.pattern, rows: rows)
            }
        }

        return project
    }
}


extension SoundDeskProject.Track.MIDIInput {
    init(from decoder: Decoder) throws {
        self.init()
        let values = try decoder.container(keyedBy: CodingKeys.self)
        inputChannel = try values.decodeIfPresent(Int.self, forKey: .inputChannel)
        monitor = try values.decodeIfPresent(Monitor.self, forKey: .monitor)
        root = try values.decodeIfPresent(Int.self, forKey: .root)
        scale = try values.decodeIfPresent(String.self, forKey: .scale) ?? scale
        snap = try values.decodeIfPresent(Bool.self, forKey: .snap) ?? snap
    }
}

/// Matches the Rust project display. Beat uses seconds on its local reference clock.
struct ProjectEditorViewports: Codable, Equatable, Sendable {
    var audio: ProjectEditorViewport?
    var midi: ProjectEditorViewport?
    var beat: ProjectEditorViewport?
}

struct ProjectEditorViewport: Codable, Equatable, Sendable {
    var zoom: Double
    var scroll: Double
    var verticalZoom: Double
    var verticalScroll: Double?

    var valid: Bool {
        zoom.isFinite && zoom > 0 && scroll.isFinite && scroll >= 0 &&
            verticalZoom.isFinite && verticalZoom > 0 &&
            (verticalScroll.map { $0.isFinite && $0 >= 0 } ?? true)
    }

#if WORKFLOW_EVIDENCE || (os(iOS) && targetEnvironment(simulator))
    func matches(_ other: Self) -> Bool {
        abs(zoom - other.zoom) < zoom * 0.00001 &&
            abs(scroll - other.scroll) * zoom < 1 &&
            abs(verticalZoom - other.verticalZoom) < 0.00001 &&
            abs((verticalScroll ?? 0) - (other.verticalScroll ?? 0)) < 1
    }
#endif
}

struct EditorViewportPreferences: Codable {
    let views: ProjectEditorViewports
    let baseline: ProjectEditorViewports

    private struct Legacy: Decodable {
        struct Viewport: Decodable {
            let x: Double
            let y: Double
            let scale: Double?
            let verticalZoom: Double?

            func converted(timeUnitsPerSecond: Double, verticalZoom: Double, scrollsVertically: Bool) -> ProjectEditorViewport? {
                guard let scale, scale.isFinite, scale > 0 else { return nil }
                let zoom = scale * timeUnitsPerSecond
                return .init(zoom: zoom, scroll: x / zoom, verticalZoom: verticalZoom, verticalScroll: scrollsVertically ? y : nil)
            }
        }
        let audio: Viewport?
        let midi: Viewport?
        let beat: Viewport?
    }

    private static func key(_ folder: URL) -> String {
        "editorViewports." + folder.standardizedFileURL.path
    }

    static func load(for folder: URL, baseline: ProjectEditorViewports,
                     sampleRate: Double, beatTicksPerSecond: Double) -> ProjectEditorViewports {
        guard let data = UserDefaults.standard.data(forKey: key(folder)) else { return baseline }
        if let saved = try? JSONDecoder().decode(Self.self, from: data) {
            return saved.baseline == baseline ? saved.views : baseline
        }
        guard baseline == .init(), let saved = try? JSONDecoder().decode(Legacy.self, from: data) else { return baseline }
        return .init(
            audio: saved.audio?.converted(timeUnitsPerSecond: 1, verticalZoom: exp2(saved.audio?.verticalZoom ?? 0), scrollsVertically: false),
            midi: saved.midi?.converted(timeUnitsPerSecond: sampleRate, verticalZoom: saved.midi?.verticalZoom ?? 0.5, scrollsVertically: true),
            beat: saved.beat?.converted(timeUnitsPerSecond: beatTicksPerSecond, verticalZoom: 1, scrollsVertically: true)
        )
    }

    func save(for folder: URL) {
        if views == baseline {
            UserDefaults.standard.removeObject(forKey: Self.key(folder))
        } else if let data = try? JSONEncoder().encode(self) {
            UserDefaults.standard.set(data, forKey: Self.key(folder))
        }
    }

#if WORKFLOW_EVIDENCE
    static func clear(for folder: URL) {
        UserDefaults.standard.removeObject(forKey: key(folder))
    }
#endif
}
