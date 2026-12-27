import Foundation
import Observation

enum CatalogKind: String, CaseIterable, Encodable {
    case effects, components, chords, sources

    var title: String { rawValue.capitalized }

    var icon: String {
        switch self {
        case .effects: "slider.horizontal.3"
        case .components: "square.stack"
        case .chords: "pianokeys"
        case .sources: "folder"
        }
    }

    var placesClips: Bool { self == .chords || self == .sources }
}

struct CatalogLibrary: Decodable {
    struct Entry: Identifiable, Decodable {
        let id: String
        let name: String
        var effectPreview: SoundDeskProject.Effect? = nil
        var componentPreview: ComponentPreview? = nil
    }

    struct ComponentPreview: Decodable {
        let layer: SoundDeskProject.Instrument.Layer?
        let bus: SoundDeskProject.Instrument.Bus?
    }

    struct Folder: Identifiable, Decodable {
        var id: String { name }
        let name: String
        let entries: [Entry]
    }

    struct Scale: Decodable, Identifiable {
        let id: String
        let name: String
        let degrees: [Int]
    }

    var midiOptionsDefaults: SoundDeskProject.Track.MIDIInput?
    var midiScales: [Scale] = []
    var effects: [Folder] = []
    var components: [Folder] = []
    var chords: [Folder] = []

    func midiOptions(for saved: SoundDeskProject.Track.SavedMIDIOptions?) -> SoundDeskProject.Track.MIDIInput? {
        guard var options = midiOptionsDefaults else { return nil }
        if let saved {
            options.inputChannel = saved.inputChannel
            options.monitor = saved.monitor ?? options.monitor
            options.root = saved.root
            options.scale = saved.scale ?? options.scale
            options.snap = saved.snap ?? options.snap
        }
        return options
    }

    static func dragSelection(from entry: String, selected: Set<String>, visible: [String]) -> [String] {
        guard visible.contains(entry) else { return [] }
        return selected.contains(entry) ? visible.filter(selected.contains) : [entry]
    }

    func folders(in kind: CatalogKind, assets: [SoundDeskProject.Asset]) -> [Folder] {
        switch kind {
        case .effects: effects
        case .components: components
        case .chords: chords
        case .sources:
            ["Audio", "MIDI", "Beats"].map { type in
                Folder(name: type, entries: assets.filter { $0.catalogType == type }.map {
                    Entry(id: $0.id.uuidString, name: $0.name ?? "Untitled source")
                })
            }
        }
    }
}

struct CatalogUnitEdit: Encodable, Equatable {
    let kind: CatalogKind
    let entries: [String]
    let track: UUID?
    var owner: UUID?
    var effect: EffectEdit?
    var instrument: InstrumentEdit?
    var before: UUID?
    var transfer: EffectTransfer?
    var removeEffects: [UUID]?
    var replaceEffect: UUID?
    var collapseEffects: Bool?
    var exactComponentOwner: Bool?
}

struct EffectTransfer: Encodable, Equatable {
    let track: UUID?
    let owner: UUID?
    let ids: [UUID]
    let duplicate: Bool
}

struct InstrumentEdit: Encodable, Equatable {
    enum Operation: String, Encodable {
        case addLayer = "add_layer"
        case removeLayers = "remove_layers"
        case placeLayers = "place_layers"
        case removeComponent = "remove_component"
        case replaceSource = "replace_source"
        case splitAmplitudeEnvelope = "split_amplitude_envelope"
        case transferComponents = "transfer_components"
        case removeComponents = "remove_components"
        case moveStrip = "move_strip", removeMacro = "remove_macro"
        case parameter, parameters, sample, modulation
    }

    struct Component: Codable, Hashable, Sendable {
        let kind: String
        var id: UUID?
    }

    struct ComponentDrop: Encodable, Equatable {
        let source: UUID
        let destination: UUID
        let components: [Component]
        var before: Component?
        var destinationIndex: Int?
        let duplicate: Bool
    }

    struct Parameter: Encodable, Equatable {
        let path: [String]
        let value: EffectValue
    }

    enum Strip: String, Encodable {
        case oscillator, macro
    }

    let operation: Operation
    var owner: UUID?
    var layers: [UUID]?
    var before: UUID?
    var duplicate: Bool?
    var component: Component?
    var typeId: String?
    var components: [Component]?
    var transfer: ComponentDrop?
    var path: [String]?
    var value: EffectValue?
    var asset: UUID?
    var strip: Strip?
    var id: UUID?
    var index: Int?
    var values: [Parameter]?
    var modulation: ModulationEdit?
}

struct EffectEdit: Encodable, Equatable {
    enum Operation: String, Encodable {
        case power, collapse, move, duplicate, remove, parameter, modulation
        case addBand = "add_band", removeBand = "remove_band", moveBand = "move_band"
    }

    let operation: Operation
    let id: UUID
    var enabled: Bool?
    var before: UUID?
    var band: Int?
    var bandId: UUID?
    var bandIds: [UUID]?
    var field: String?
    var value: EffectValue?
    var modulation: ModulationEdit?
    var parameters: [String: EffectValue]?

    func applyingParameters(to authored: [String: EffectValue]) -> [String: EffectValue] {
        guard let parameters else { return authored }
        var settings = authored
        if let index = band {
            guard var bands = settings["bands"]?.array, bands.indices.contains(index),
                  var values = bands[index].object,
                  values["id"]?.choice.flatMap(UUID.init(uuidString:)) == bandId else { return authored }
            values.merge(parameters) { _, proposed in proposed }
            bands[index] = .object(values)
            settings["bands"] = .array(bands)
        } else {
            guard bandId == nil else { return authored }
            settings.merge(parameters) { _, proposed in proposed }
        }
        return settings
    }
}

struct ModulationEdit: Encodable, Equatable {
    enum Operation: String, Encodable {
        case open, add, remove, duplicate, copy, move, assign, source, power, amount, sidechain
    }

    let operation: Operation
    var id: UUID?
    var before: UUID?
    var enabled: Bool?
    var destination: ParameterModulation.Destination?
    var source: ParameterModulation.Provider?
    var track: UUID?
    var amount: Double?
    var settings: [String: EffectValue]?
}

struct ParameterModulation: Decodable, Sendable {
    struct Destination: Codable, Hashable, Sendable {
        let parameter: String
        let target: UUID?
    }

    struct Provider: Codable, Hashable, Sendable {
        let layer: UUID
        let unit: UUID

        private enum CodingKeys: String, CodingKey { case layer, unit, envelope }

        init(from decoder: Decoder) throws {
            let fields = try decoder.container(keyedBy: CodingKeys.self)
            layer = try fields.decode(UUID.self, forKey: .layer)
            unit = try fields.decodeIfPresent(UUID.self, forKey: .unit) ?? fields.decode(UUID.self, forKey: .envelope)
        }

        func encode(to encoder: Encoder) throws {
            var fields = encoder.container(keyedBy: CodingKeys.self)
            try fields.encode(layer, forKey: .layer)
            try fields.encode(unit, forKey: .unit)
        }
    }

    struct Choice: Decodable, Identifiable, Sendable {
        var id: Destination { destination }
        let destination: Destination
        let label: String
        let group: String?
        let limit: Double
        let sources: [Source]?
    }

    struct Source: Decodable, Identifiable, Sendable {
        struct Identity: Hashable {
            let provider: Provider?
            let track: UUID?
        }
        var id: Identity { .init(provider: source, track: track) }
        let source: Provider?
        let track: UUID?
        let group: String
        let groupId: UUID?
        let label: String
        let available: Bool?
        let beat: UUID?
    }

    struct Route: Decodable, Identifiable, Sendable {
        let id: UUID
        let parameter: String
        let target: UUID?
        let source: Provider?
        let sidechain: [String: EffectValue]?
        let amount: Double
        let enabled: Bool

        var destination: Destination { .init(parameter: parameter, target: target) }
        var track: UUID? { sidechain?["track"]?.choice.flatMap(UUID.init(uuidString:)) }
    }

    var destinations: [Choice] = []
    var sources: [Source] = []
    var routes: [Route] = []
}

enum EffectValue: Codable, Equatable, Sendable {
    case flag(Bool), number(Double), choice(String), object([String: Self]), array([Self]), none

    init(from decoder: Decoder) throws {
        let value = try decoder.singleValueContainer()
        if value.decodeNil() { self = .none }
        else if let flag = try? value.decode(Bool.self) { self = .flag(flag) }
        else if let number = try? value.decode(Double.self) { self = .number(number) }
        else if let choice = try? value.decode(String.self) { self = .choice(choice) }
        else if let object = try? value.decode([String: Self].self) { self = .object(object) }
        else { self = .array(try value.decode([Self].self)) }
    }

    func encode(to encoder: Encoder) throws {
        var value = encoder.singleValueContainer()
        switch self {
        case .flag(let flag): try value.encode(flag)
        case .number(let number): try value.encode(number)
        case .choice(let choice): try value.encode(choice)
        case .object(let object): try value.encode(object)
        case .array(let array): try value.encode(array)
        case .none: try value.encodeNil()
        }
    }

    var flag: Bool? { if case .flag(let flag) = self { flag } else { nil } }
    var number: Double? { if case .number(let number) = self { number } else { nil } }
    var choice: String? { if case .choice(let choice) = self { choice } else { nil } }
    var object: [String: Self]? { if case .object(let object) = self { object } else { nil } }
    var array: [Self]? { if case .array(let array) = self { array } else { nil } }
}

struct ModulationIndicator: Decodable, Equatable, Sendable {
    let range: [Double]?
    let live: Double?
    var high: Double? = nil
}

struct InstrumentDisplay: Decodable, Equatable, Sendable {
    struct Grains: Decodable, Equatable, Sendable {
        let scan: Double
        let jitter: Double
        let positions: [Double]
    }

    var controls: [String: ModulationIndicator] = [:]
    var hosted: [String: [String: ModulationIndicator]] = [:]
    var grains: [String: Grains] = [:]
}

struct EffectTelemetry: Decodable, Equatable, Sendable {
    struct Request: Encodable, Equatable, Sendable {
        let id: UUID
        let includeBody: Bool

        static func monitoring(_ effect: SoundDeskProject.Effect) -> Self? {
            let state = effect.unit.state
            // Installed effects keep their readings even when their catalog entry disappears.
            guard state["enabled"]?.flag != false || state["modulations"]?.array?.isEmpty == false else { return nil }
            return .init(id: effect.id, includeBody: state["collapsed"]?.flag != true)
        }
    }

    struct EqualizerResponse: Decodable, Equatable, Sendable {
        let points: [Double]
        let bands: [[Double]]
    }

    struct Dynamics: Decodable, Equatable, Sendable {
        let detector: Double
        let reduction: Double
        let history: [[Double]]
    }

    struct Loudness: Decodable, Equatable, Sendable {
        let summary: [Double?]
        let momentary: [Double?]
        let shortTerm: [Double?]
        let held: Bool
    }

    struct Meter: Decodable, Equatable, Sendable {
        let value: Double
        var peak: Double? = nil
    }

    let spectrum: [Double]?
    let dynamics: Dynamics?
    let bands: [String: Dynamics]?
    let loudness: Loudness?
    let output: [Meter]?
    let bandLevels: [String: Meter]?
    let fixedLevels: [Double]?
    let reduction: Meter?
    let soloBands: [UUID]?
    var modulation: [String: ModulationIndicator]? = nil
    var equalizerResponse: EqualizerResponse? = nil
}

struct EffectViewport: Equatable {
    private let span: Range<CGFloat>

    init(_ visible: CGRect) {
        // Prefetch near each edge and avoid rebuilding the lane for every scroll pixel.
        let step: CGFloat = 64
        span = (floor(visible.minX / step) * step)..<(ceil(visible.maxX / step) * step)
    }

    func intersects(_ effect: Range<CGFloat>) -> Bool { span.overlaps(effect) }
}

@MainActor
protocol EffectSpectrumDisplay: AnyObject {
    func showSpectrum(_ samples: [Double])
}

/// Observe live readings in plot and meter views without invalidating their controls or the scroll view.
@MainActor
@Observable
final class EffectMonitor {
    @ObservationIgnored private var spectrum: [Double] = []
    @ObservationIgnored weak var spectrumDisplay: (any EffectSpectrumDisplay)? {
        didSet { spectrumDisplay?.showSpectrum(spectrum) }
    }
    private(set) var dynamics: EffectTelemetry.Dynamics?
    private(set) var bands: [String: EffectTelemetry.Dynamics]?
    private(set) var loudness: EffectTelemetry.Loudness?
    private(set) var output: [EffectTelemetry.Meter]?
    private(set) var bandLevels: [String: EffectTelemetry.Meter]?
    private(set) var fixedLevels: [Double]?
    private(set) var reduction: EffectTelemetry.Meter?
    private(set) var soloBands: [UUID]?
    private(set) var modulation: [String: ModulationIndicator]?
    private(set) var equalizerResponse: EffectTelemetry.EqualizerResponse?

    func update(_ reading: EffectTelemetry?) {
        let samples = reading?.spectrum.flatMap { $0.count > 1 ? $0 : nil } ?? []
        if spectrum != samples {
            spectrum = samples
            spectrumDisplay?.showSpectrum(samples)
        }
        if dynamics != reading?.dynamics { dynamics = reading?.dynamics }
        if bands != reading?.bands { bands = reading?.bands }
        if loudness != reading?.loudness { loudness = reading?.loudness }
        if output != reading?.output { output = reading?.output }
        if bandLevels != reading?.bandLevels { bandLevels = reading?.bandLevels }
        if fixedLevels != reading?.fixedLevels { fixedLevels = reading?.fixedLevels }
        if reduction != reading?.reduction { reduction = reading?.reduction }
        if soloBands != reading?.soloBands { soloBands = reading?.soloBands }
        if modulation != reading?.modulation { modulation = reading?.modulation }
        if equalizerResponse != reading?.equalizerResponse { equalizerResponse = reading?.equalizerResponse }
    }
}

struct EffectResponse: Decodable, Sendable {
    struct Dynamics: Decodable, Sendable, Equatable {
        let minimum: Double
        let knee: [[Double]]

        static func plottedOutput(at inputPosition: Double, samples: [Double?], in range: ClosedRange<Double>) -> Double? {
            guard (0...1).contains(inputPosition), samples.count > 1 else { return nil }
            let position = inputPosition * Double(samples.count - 1)
            let index = min(Int(position), samples.count - 2)
            guard let a = samples[index], a.isFinite, let b = samples[index + 1], b.isFinite else { return nil }
            // Match the segment drawn between these samples after clipping each endpoint to the plot.
            let start = min(range.upperBound, max(range.lowerBound, a))
            let end = min(range.upperBound, max(range.lowerBound, b))
            return start + (end - start) * (position - Double(index))
        }
    }

    var points: [Double] = []
    var bands: [[Double]] = []
    var dynamics: Dynamics?
}

@MainActor
@Observable
final class EffectResponseLoader {
    struct Request: Equatable {
        let band: UUID?
        let settings: [String: EffectValue]
        let preview: EffectEdit?

        func hasSameSettings(as other: Self) -> Bool { band == other.band && settings == other.settings }
    }

    private struct Snapshot {
        let request: Request
        let response: EffectResponse
    }

    private var authored: Snapshot?
    private var displayed: Snapshot?
    @ObservationIgnored private var requested: Request?
    @ObservationIgnored private var generation = 0
    @ObservationIgnored private var task: Task<Void, Never>?

    func response(for request: Request) -> EffectResponse {
        if request.preview == nil, let authored, authored.request.hasSameSettings(as: request) {
            return authored.response
        }
        guard let displayed, displayed.request.band == request.band else { return .init() }
        return displayed.response
    }

    func update(_ request: Request, load: @escaping (UUID?, EffectEdit?) async -> EffectResponse) {
        guard request != requested else { return }
        if let requested, !request.hasSameSettings(as: requested) || (requested.preview == nil) != (request.preview == nil) {
            generation += 1
        }
        requested = request
        guard task == nil else { return }
        task = Task { [weak self] in
            while let next = self?.requested, let generation = self?.generation {
                let response = await load(next.band, next.preview)
                guard !Task.isCancelled, let self, let requested else { return }
                let snapshot = Snapshot(request: next, response: response)
                if next.preview == nil && next.hasSameSettings(as: requested) {
                    authored = snapshot
                }
                // Paint completed samples during a drag while keeping only the newest pending request.
                if generation == self.generation {
                    displayed = snapshot
                    if next == requested { break }
                }
            }
            self?.task = nil
        }
    }

    func stop() {
        task?.cancel()
        task = nil
        requested = nil
    }
}
