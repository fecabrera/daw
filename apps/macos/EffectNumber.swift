#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct EffectKnobSpec {
    let range: ClosedRange<Double>
    let reset: Double
    let center: Double?
    let scale: Scale
    let step: Double?
    private let editRange: ClosedRange<Double>

    enum Scale {
        case linear, logarithmic, logarithmicFromZero, frequency, resonance, gain, ambientTone
        case modulationGain, modulationQ, drive
    }

    private static let minimumQ = 0.1
    private static let octaveSteps = 24.0

    init(_ range: ClosedRange<Double>, reset: Double = 0, center: Double? = nil,
         scale: Scale = .linear, step: Double? = nil, editRange: ClosedRange<Double>? = nil) {
        self.range = range
        let editRange = editRange ?? range
        self.editRange = editRange
        self.reset = min(editRange.upperBound, max(editRange.lowerBound, reset))
        self.center = center
        self.scale = scale
        self.step = step
    }

    static func frequency(_ range: ClosedRange<Double> = 20...20_000, reset: Double = 1000,
                          editRange: ClosedRange<Double>? = nil) -> Self {
        .init(range, reset: reset, scale: .frequency, editRange: editRange)
    }

    static func ambientFrequency(reset: Double = 0.5) -> Self {
        .init(0...1, reset: reset, scale: .ambientTone)
    }

    static func resonance(reset: Double = 1 / sqrt(2)) -> Self {
        .init(minimumQ...10, reset: reset, scale: .resonance)
    }

    /// A parameter stored in dB, with a keyboard step in dB.
    static func drive(_ db: ClosedRange<Double>, reset: Double = 0, step: Double) -> Self {
        .init(db, reset: reset, center: db.lowerBound < 0 ? 0 : nil, scale: .drive, step: step)
    }

    /// A parameter stored as a fraction of the positive dB limit.
    static func normalizedDrive(_ db: ClosedRange<Double>, reset: Double = 0, stepDB: Double) -> Self {
        let fullScale = db.upperBound
        return drive((db.lowerBound / fullScale)...1, reset: reset, step: stepDB / fullScale)
    }

    /// Unitless drive intensity for processors without a dB drive parameter.
    static func driveIntensity(reset: Double = 0, step: Double) -> Self {
        drive(0...1, reset: reset, step: step)
    }

    var isFrequency: Bool { scale == .frequency || scale == .ambientTone }
    var supportsArrowKeys: Bool { isFrequency || scale == .resonance || scale == .modulationQ || scale == .drive }
    var hasSteppedDrag: Bool { step != nil && scale != .drive }

    private var hertzRange: ClosedRange<Double> { scale == .ambientTone ? 20...120 : range }

    private func hertz(_ value: Double) -> Double {
        scale == .ambientTone ? hertzRange.lowerBound + value * (hertzRange.upperBound - hertzRange.lowerBound) : value
    }

    private func frequencyParameter(_ hertz: Double) -> Double {
        scale == .ambientTone ? (hertz - hertzRange.lowerBound) / (hertzRange.upperBound - hertzRange.lowerBound) : hertz
    }

    func withReset(_ value: Double?) -> Self {
        .init(range, reset: value ?? reset, center: center, scale: scale, step: step, editRange: editRange)
    }

    func limited(to editRange: ClosedRange<Double>) -> Self {
        .init(range, reset: reset, center: center, scale: scale, step: step, editRange: editRange)
    }

    func constrained(_ value: Double) -> Double {
        min(editRange.upperBound, max(editRange.lowerBound, value))
    }

    func adjusting(_ value: Double, by direction: Double) -> Double {
        // The shared frequency knob takes 24 steps per octave in egui.
        if isFrequency { return constrained(frequencyParameter(hertz(value) * exp2(direction / Self.octaveSteps))) }
        if scale == .resonance { return constrained(value * exp2(direction / Self.octaveSteps)) }
        if scale == .modulationQ {
            let sign = value < 0 ? -1.0 : 1.0
            let native = (Self.minimumQ + abs(value)) * exp2(sign * direction / Self.octaveSteps)
            return constrained(sign * (native - Self.minimumQ))
        }
        if let step { return constrained(value + direction * step) }
        return self.value(at: position(value) + direction * 0.01)
    }

    func position(_ value: Double) -> Double {
        let bounded = min(range.upperBound, max(range.lowerBound, value))
        switch scale {
        case .logarithmicFromZero: return log1p(bounded) / log1p(range.upperBound)
        case .gain: return TrackKnob.Kind.gain.position(bounded)
        case .modulationGain:
            let gain = TrackKnob.Kind.gain
            let span = 0.5 - gain.position(range.lowerBound)
            return 0.5 + (bounded < 0 ? -0.5 : 0.5) * (0.5 - gain.position(-abs(bounded))) / span
        case .modulationQ:
            return 0.5 + (bounded < 0 ? -0.5 : 0.5)
                * log1p(abs(bounded) / Self.minimumQ) / log1p(range.upperBound / Self.minimumQ)
        case .logarithmic, .resonance, .frequency, .ambientTone:
            let bounds = hertzRange
            return log(hertz(bounded) / bounds.lowerBound) / log(bounds.upperBound / bounds.lowerBound)
        case .drive where center != nil:
            return 0.5 + 0.5 * bounded / (bounded < 0 ? -range.lowerBound : range.upperBound)
        case .drive, .linear: return (bounded - range.lowerBound) / (range.upperBound - range.lowerBound)
        }
    }

    func value(at position: Double) -> Double {
        let position = min(1, max(0, position))
        let value = switch scale {
        case .logarithmicFromZero: expm1(position * log1p(range.upperBound))
        case .gain: TrackKnob.Kind.gain.value(at: position)
        case .modulationGain:
            gainModulationValue(at: position)
        case .modulationQ:
            (position < 0.5 ? -Self.minimumQ : Self.minimumQ)
                * expm1(abs(2 * position - 1) * log1p(range.upperBound / Self.minimumQ))
        case .logarithmic, .resonance, .frequency, .ambientTone:
            frequencyParameter(hertzRange.lowerBound * pow(hertzRange.upperBound / hertzRange.lowerBound, position))
        case .drive where center != nil:
            (2 * position - 1) * (position < 0.5 ? -range.lowerBound : range.upperBound)
        case .drive, .linear: range.lowerBound + position * (range.upperBound - range.lowerBound)
        }
        if scale == .drive { return constrained(value) }
        let snapped = step.map { (value / $0).rounded() * $0 } ?? value
        return constrained(snapped)
    }

    private func gainModulationValue(at position: Double) -> Double {
        let gain = TrackKnob.Kind.gain
        let span = 0.5 - gain.position(range.lowerBound)
        let magnitude = -gain.value(at: 0.5 - abs(2 * position - 1) * span)
        return position < 0.5 ? -magnitude : magnitude
    }

}

/// Presentation units for the effects that use the shared labeled knob rows.
enum EffectKnobReadout: Equatable {
    case percent, mix, gain, preDelay, shimmerPitch, glide, envelopeTime, pitch, cents
    case drive(ClosedRange<Double>)
    case frequency(String?, String?)
    case ambientTone
    case decimal(String, digits: Int, min: String? = nil, max: String? = nil)
    case milliseconds(String?, String?)
    case percentage(String?, String?, fullScale: Double = 1)
    case modulationAmount(ModulationAmount)

    static let audioFrequency = Self.frequency("20", "20k")

    var endpoints: (String, String)? {
        switch self {
        case .percent: ("0", "100")
        case .mix: ("Dry", "Wet")
        case .gain: ("−∞", "+12")
        case .drive(let range): (range.lowerBound < 0 ? "−100%" : "0%", range.lowerBound < 0 ? "+100%" : "100%")
        case .preDelay: ("0", "1k")
        case .shimmerPitch: ("−12", "+12")
        case .ambientTone: ("20", "120")
        case .envelopeTime: ("0 ms", "10 s")
        case .pitch: ("−48", "+48")
        case .cents: ("−100", "+100")
        case .modulationAmount(let amount): amount.endpoints
        case let .frequency(minimum?, maximum?), let .milliseconds(minimum?, maximum?), let .decimal(_, _, minimum?, maximum?),
             let .percentage(minimum?, maximum?, _): (minimum, maximum)
        default: nil
        }
    }

    var referenceValues: [Double] {
        switch self {
        case .gain: [-1000, -40, -30, -20, -15, -10, -6, -3, 0, 3, 6, 9, 12]
        case .pitch: Array(stride(from: -48.0, through: 48.0, by: 12))
        case .modulationAmount(let amount): amount.referenceValues
        default: []
        }
    }

    func label(_ value: Double, locale: Locale = .current) -> String {
        let decimal = FloatingPointFormatStyle<Double>.number.locale(locale).grouping(.never)
        switch self {
        case .modulationAmount(let amount): return amount.label(value, locale: locale)
        case .percent, .mix:
            return value.formatted(.percent.locale(locale).precision(.fractionLength(0)))
        case .percentage(_, _, let fullScale):
            return (value / fullScale).formatted(.percent.locale(locale).precision(.fractionLength(0)))
        case .drive(let range):
            let fraction = range.lowerBound < 0
                ? value / (value < 0 ? -range.lowerBound : range.upperBound)
                : (value - range.lowerBound) / (range.upperBound - range.lowerBound)
            let rounded = (fraction * 1000).rounded() / 1000
            let percent = FloatingPointFormatStyle<Double>.Percent(locale: locale).precision(.fractionLength(0...1))
            return (rounded == 0 ? 0 : rounded).formatted(
                percent.sign(strategy: range.lowerBound < 0 ? .always(includingZero: false) : .automatic)
            )
        case .frequency, .ambientTone:
            let frequency = self == .ambientTone ? 20 + 100 * value : value
            return frequency < 1000 ? frequency.formatted(decimal.precision(.fractionLength(0))) + " Hz"
                : (frequency / 1000).formatted(decimal.precision(.fractionLength(1))) + " kHz"
        case .decimal(let unit, let digits, _, _):
            let number = value.formatted(decimal.precision(.fractionLength(digits)))
            if unit == "Q" { return "Q " + number }
            if ["°", ":1", "×", ""].contains(unit) { return number + unit }
            return number + " " + unit
        case .gain where value <= -1000:
            return "−∞ dB"
        case .gain:
            return value.formatted(decimal.precision(.fractionLength(1))) + " dB"
        case .glide:
            return value == 0 ? "Off" : value.formatted(decimal.precision(.fractionLength(0))) + " ms"
        case .envelopeTime:
            return value < 1000 ? value.formatted(decimal.precision(.fractionLength(1))) + " ms"
                : (value / 1000).formatted(decimal.precision(.fractionLength(2))) + " s"
        case .pitch, .cents:
            return value.formatted(decimal.sign(strategy: .always(includingZero: false))
                .precision(.fractionLength(self == .cents && value != 0 ? 1 : 0)))
        case .preDelay, .milliseconds:
            return value.formatted(decimal.precision(.fractionLength(value < 10 ? 1 : 0))) + " ms"
        case .shimmerPitch:
            // Match shimmer_pitch in the shared DSP. The saved value is a step index.
            let magnitude = abs(value)
            let semitones = value.sign == .minus ? -max(magnitude / 4, magnitude - 3) : max(magnitude / 4, magnitude - 3)
            return semitones.formatted(decimal.sign(strategy: .always()).precision(.fractionLength(0...2))) + " st"
        }
    }

    func input(_ text: String, locale: Locale = .current) -> Double? {
        var number = text.trimmingCharacters(in: .whitespaces)
        if self == .glide && number.localizedCaseInsensitiveCompare("Off") == .orderedSame { return 0 }
        if case .modulationAmount(let amount) = self, amount.isTimeRatio {
            if number == "×1/64" || number == "1/64" { return -6 }
            if number.hasPrefix("×") { number.removeFirst() }
        }
        let suffix: String = switch self {
        case .percent, .mix, .percentage, .drive: "%"
        case .gain: "dB"
        case .glide, .preDelay, .milliseconds: "ms"
        case .envelopeTime: number.hasSuffix("ms") ? "ms" : number.hasSuffix("s") ? "s" : ""
        case .pitch, .cents: ""
        case .shimmerPitch: "st"
        case .frequency, .ambientTone: number.hasSuffix("kHz") ? "kHz" : "Hz"
        case .decimal(let unit, _, _, _): unit
        case .modulationAmount(let amount): amount.unit
        }
        if suffix == "Q", number.hasPrefix("Q") {
            number = String(number.dropFirst()).trimmingCharacters(in: .whitespaces)
        } else if number.hasSuffix(suffix) {
            number = String(number.dropLast(suffix.count)).trimmingCharacters(in: .whitespaces)
        }
        number = number.replacingOccurrences(of: "−", with: "-")
        if number.hasPrefix("+") { number.removeFirst() }
        if self == .gain && number == "-∞" { return -1000 }
        let unsigned = number.hasPrefix("-") ? String(number.dropFirst()) : number
        let parts = unsigned.components(separatedBy: locale.decimalSeparator ?? ".")
        guard parts.count <= 2, parts.contains(where: { !$0.isEmpty }),
              parts.allSatisfy({ $0.allSatisfy(\.isWholeNumber) }),
              let value = try? Double(number, format: .number.locale(locale), lenient: false),
              value.isFinite else { return nil }
        switch self {
        case .modulationAmount(let amount): return amount.savedValue(value)
        case .percent, .mix: return value / 100
        case .percentage(_, _, let fullScale): return value * fullScale / 100
        case .drive(let range):
            let percent = value / 100
            return range.lowerBound < 0
                ? percent * (percent < 0 ? -range.lowerBound : range.upperBound)
                : range.lowerBound + percent * (range.upperBound - range.lowerBound)
        case .frequency: return value * (suffix == "kHz" ? 1000 : 1)
        case .envelopeTime: return value * (suffix == "s" ? 1000 : 1)
        case .ambientTone: return (value * (suffix == "kHz" ? 1000 : 1) - 20) / 100
        case .shimmerPitch:
            let magnitude = abs(value)
            return (magnitude <= 1 ? value * 4 : value + (value < 0 ? -3 : 3)).rounded()
        default: return value
        }
    }
}

/// Display signed connection amounts in the destination's units.
struct ModulationAmount: Equatable {
    let parameter: String
    let limit: Double

    var isTimeRatio: Bool { ["envelope_attack", "envelope_decay", "envelope_release"].contains(parameter) }

    var unit: String {
        switch parameter {
        case "oscillator_cents": "cents"
        case "pitch", "grain_pitch", "grain_pitch_jitter", "hosted_value", "direction_mixer_spread": ""
        case "bitcrusher_resolution": "bits"
        case "grain_speed", "grain_overlap", "bitcrusher_downsampling": "×"
        case "compressor_ratio": ":1"
        case "auto_filter_sync_phase", "auto_filter_stereo_phase", "chorus_phase", "direction_mixer_direction": "°"
        case "resonance", "eq_band_q", "eq_low_q", "eq_high_q": "Q"
        case "grain_size", "limiter_lookahead", "chorus_delay", "plate_pre_delay", "shimmer_pre_delay": "ms"
        case "frequency", "color_frequency", "lfo_rate", "auto_filter_strength", "compressor_attack", "compressor_release",
             "limiter_release", "eq_band_frequency", "eq_low_frequency", "eq_high_frequency", "stereo_spread_lower_frequency",
             "stereo_spread_upper_frequency", "ott_low_frequency", "ott_high_frequency", "ott_low_attack", "ott_mid_attack",
             "ott_high_attack", "ott_low_release", "ott_mid_release", "ott_high_release", "plate_decay", "plate_high_pass",
             "plate_low_pass", "ambient_decay", "chorus_rate": "oct"
        case "level", "volume", "drive_input", "oscillator_gain", "sampler_gain", "noise_level", "limiter_input", "limiter_ceiling",
             "saturator_drive", "bitcrusher_drive", "eq_band_gain", "eq_low_gain", "eq_mid_gain", "eq_high_gain",
             "compressor_threshold", "compressor_knee", "harmonic_input", "harmonic_limit", "ott_low_input", "ott_mid_input",
             "ott_high_input", "ott_low_output", "ott_mid_output", "ott_high_output", "transient_attack", "transient_pump",
             "transient_sustain": "dB"
        case "oscillator_width", "chorus_width", "chorus_feedback", "compressor_curve", "plate_drive": "%"
        default: limit == 1 && !isTimeRatio ? "%" : ""
        }
    }

    private var displayScale: Double { unit == "%" ? (parameter == "oscillator_width" ? 1 : parameter == "plate_drive" ? 100 / 12 : 100) : 1 }

    var endpoints: (String, String) {
        if isTimeRatio { return ("×1/64", "×64") }
        let limit = self.limit * displayScale
        let text = limit == 1000 ? "1k" : limit.formatted(.number.grouping(.never).precision(.fractionLength(0...2)))
        return ("−" + text, "+" + text)
    }

    var referenceValues: [Double] {
        let interval: Double
        switch parameter {
        case "pitch": interval = 12
        case "saturator_drive", "eq_band_gain", "eq_low_gain", "eq_mid_gain", "eq_high_gain", "limiter_input": interval = 6
        case "auto_filter_strength": interval = 1
        case "level", "volume", "drive_input", "oscillator_gain", "sampler_gain", "noise_level":
            return [-20, -15, -10, -6, -3, 0, 3, 6, 10, 15, 20].filter { abs($0) <= limit }
        default: return []
        }
        return Array(stride(from: -limit, through: limit, by: interval))
    }

    var knob: EffectKnobSpec {
        let scale: EffectKnobSpec.Scale = switch parameter {
        case "level", "volume", "drive_input", "oscillator_gain", "sampler_gain", "noise_level": .modulationGain
        case "resonance", "eq_band_q", "eq_low_q", "eq_high_q": .modulationQ
        default: .linear
        }
        let step: Double? = ["pitch", "bitcrusher_resolution", "bitcrusher_downsampling"].contains(parameter) ? 1 : nil
        return .init(-limit...limit, center: 0, scale: scale, step: step)
    }

    func label(_ value: Double, locale: Locale) -> String {
        let decimal = FloatingPointFormatStyle<Double>.number.locale(locale).grouping(.never)
        if isTimeRatio {
            let ratio = exp2(value)
            return "×" + ratio.formatted(decimal.precision(.fractionLength(0...(ratio < 1 ? 6 : 2))))
        }
        let digits: ClosedRange<Int> = switch unit {
        case "%", "°", "bits": 0...0
        case "dB", "ms", "cents", ":1": 1...1
        case "Q": 2...2
        default: 0...2
        }
        let text = (value * displayScale).formatted(decimal.sign(strategy: .always()).precision(.fractionLength(digits)))
        if unit == "Q" { return "Q " + text }
        if ["", "%", "°", "×", ":1"].contains(unit) { return text + unit }
        return text + " " + unit
    }

    func savedValue(_ value: Double) -> Double? {
        if isTimeRatio { return value > 0 ? log2(value) : nil }
        return value / displayScale
    }
}

@MainActor
final class EffectKnobSession {
    private var owner: UUID?
    private var rollback: (() -> Void)?

    func begin(_ id: UUID, rollback: @escaping () -> Void) {
        guard owner != id else { return }
        cancel()
        owner = id
        self.rollback = rollback
    }

    func finish(_ id: UUID) -> Bool {
        guard owner == id else { return false }
        owner = nil
        rollback = nil
        return true
    }

    func cancel(_ id: UUID) {
        if owner == id { cancel() }
    }

    @discardableResult
    func cancel() -> Bool {
        guard let rollback else { return false }
        owner = nil
        self.rollback = nil
        rollback()
        return true
    }
}

struct EffectKnobEdit<Value> {
    let session: EffectKnobSession
    let pending: Bool
    let preview: (Value?) -> Void
    let commit: (Value) -> Bool

    func map<Input>(_ transform: @escaping (Input) -> Value) -> EffectKnobEdit<Input> {
        .init(session: session, pending: pending, preview: { preview($0.map(transform)) },
              commit: { commit(transform($0)) })
    }
}

struct KnobDragMotion {
    private var translation: CGFloat = 0
    private var rawPosition: Double?
    private var wasFine: Bool?

    mutating func position(at translation: CGFloat, fine: Bool, initial: Double,
                           previous: Double, reset: Double, stepped: Bool) -> Double? {
        let delta = translation - self.translation
        self.translation = translation
        guard delta != 0 else { return nil }

        let travel: CGFloat = fine ? 960 : 96
        var raw = rawPosition ?? initial
        if let wasFine, wasFine != fine, !stepped, previous == reset {
            raw = reset
        }
        raw -= delta / travel
        rawPosition = raw
        wasFine = fine
        return stepped ? raw : ControlDetents.snappedPosition(raw, to: reset, travel: travel)
    }
}

struct EffectKnobDrag<Value: Equatable>: ViewModifier {
    @Binding var draft: Value?
    let value: Value
    let enabled: Bool
    let edit: EffectKnobEdit<Value>
    let changed: (DragGesture.Value, Value, inout KnobDragMotion) -> Value

    @GestureState private var tracking = false
    @State private var id = UUID()
    @State private var cancelled = false
    @State private var awaitingCommit = false
    @State private var motion = KnobDragMotion()

    private var canDrag: Bool { enabled && !edit.pending }

    func body(content: Content) -> some View {
        content.gesture(DragGesture(minimumDistance: 2)
            .updating($tracking) { _, active, _ in active = true }
            .onChanged { movement in
                guard canDrag, !cancelled, !awaitingCommit else { return }
                let previous = draft ?? value
                let next = changed(movement, previous, &motion)
                guard next != previous else { return }
                edit.session.begin(id) {
                    cancelled = true
                    if draft != nil, draft != value { edit.preview(nil) }
                    draft = nil
                }
                draft = next
                edit.preview(next == value ? nil : next)
            }
            .onEnded { movement in
                defer {
                    motion = .init()
                    if !awaitingCommit { draft = nil }
                }
                guard canDrag, !cancelled, let previous = draft else {
                    edit.session.cancel(id)
                    return
                }
                let final = changed(movement, previous, &motion)
                guard final != value else {
                    edit.session.cancel(id)
                    return
                }
                guard edit.session.finish(id) else { return }
                draft = final
                awaitingCommit = edit.commit(final)
                if !awaitingCommit { edit.preview(nil) }
            })
            .onChange(of: tracking) { _, active in
                if !active {
                    edit.session.cancel(id)
                    motion = .init()
                    cancelled = false
                    if !awaitingCommit { draft = nil }
                }
            }
            .onChange(of: canDrag) { _, active in
                if !active { edit.session.cancel(id) }
            }
            .onChange(of: edit.pending) { wasPending, pending in
                if wasPending && !pending && awaitingCommit {
                    awaitingCommit = false
                    draft = nil
                }
            }
            .onChange(of: value) { _, _ in
                edit.session.cancel(id)
                if awaitingCommit { awaitingCommit = false; draft = nil }
            }
            .onDisappear { edit.session.cancel(id) }
    }
}

struct EffectNumber: View {
    let name: String
    let value: Double
    let spec: EffectKnobSpec?
    let accent: Color
    let railColor: Color
    var knobSize: CGFloat = KnobFace.regularSize
    var readout: EffectKnobReadout?
    var stripControl = false
    var showsEndpoints = true
    var modulation: () -> ModulationIndicator? = { nil }
    let liveEdit: EffectKnobEdit<Double>
    let submit: (Double) -> Void
    @State private var draft = ""
    @State private var dragging: Double?
    @FocusState private var focused: Bool
    @Environment(\.isEnabled) private var enabled
    @Environment(\.soundDeskOpenModulation) private var openModulation

    private var endpoints: (String, String)? { showsEndpoints ? readout?.endpoints : nil }

    var body: some View {
        VStack(spacing: knobSize <= 22 ? 0 : 1) {
            if readout == nil {
                Text(name).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
            }
            TextField(name, text: $draft)
                .labelsHidden()
                .font(readout == nil ? .system(size: 11, design: .monospaced) : .system(size: 9).monospacedDigit())
                .multilineTextAlignment(.center)
                .textFieldStyle(.plain)
                .focused($focused)
                .onSubmit {
                    if draft != description(value) {
                        if let readout, let candidate = readout.input(draft), let spec {
                            let bounded = spec.constrained(candidate)
                            commit(spec.step == nil ? bounded : spec.value(at: spec.position(bounded)))
                        } else if readout == nil, let candidate = try? Double(draft, format: .number), candidate.isFinite {
                            commit(candidate)
                        }
                    }
                    focused = false
                }
                .frame(width: stripControl ? 62 : nil)
                .anchorPreference(key: StripDragControlBounds.self, value: .bounds) { stripControl ? [$0] : [] }
            if let spec { knob(spec) }
            if let (minimum, maximum) = endpoints {
                HStack(spacing: 5) {
                    Text(minimum).lineLimit(1).fixedSize(horizontal: true, vertical: false)
                        .frame(minWidth: 23, alignment: .leading)
                    Text(maximum).lineLimit(1).fixedSize(horizontal: true, vertical: false)
                        .frame(minWidth: 23, alignment: .trailing)
                }
                .font(.system(size: 9).monospacedDigit())
                .accessibilityHidden(true)
            } else if readout != nil {
                Color.clear.frame(height: 11).accessibilityHidden(true)
            }
        }
        .onChange(of: value, initial: true) { _, _ in updateReadout() }
        .onChange(of: dragging) { _, _ in updateReadout() }
        .onChange(of: focused) { _, active in if !active { updateReadout() } }
    }

    private func knob(_ spec: EffectKnobSpec) -> some View {
        let displayedValue = description(dragging ?? value)
        let arcStart = readout == .gain ? 0 : spec.center.map(spec.position) ?? 0
        let resetPosition = spec.position(spec.reset)
        let primaryReference = spec.scale == .resonance ? resetPosition : 0.5
        let referencePositions = spec.scale == .resonance ? [resetPosition] : readout?.referenceValues.map(spec.position) ?? []
        let ticks = referencePositions.isEmpty ? KnobFace.centerIndicator : referencePositions
        let indicators = endpoints == nil ? ticks : ticks + [0, 1]
        let indicator = modulation()
        let liveValue = indicator?.live.map { "Modulated value \(description($0))" }
        return KnobFace(position: spec.position(dragging ?? value), zero: arcStart,
                                accent: accent, railColor: railColor, size: knobSize,
                                referencePositions: referencePositions, primaryReference: primaryReference,
                                modulated: indicator != nil,
                                modulationRange: indicator?.range?.map(spec.position),
                                modulationPositions: [indicator?.live, indicator?.high].compactMap { $0 }.map(spec.position))
            .contentShape(Rectangle())
            .anchorPreference(key: StripDragControlBounds.self, value: .bounds) { stripControl ? [$0] : [] }
            .modifier(EffectKnobDrag(draft: $dragging, value: value, enabled: enabled, edit: liveEdit,
                                            changed: { movement, previous, motion in
                let fine = SoundDeskInput.event?.modifierFlags.contains(.shift) == true
                guard let position = motion.position(at: movement.translation.height, fine: fine,
                                                     initial: spec.position(value), previous: spec.position(previous),
                                                     reset: resetPosition, stepped: spec.hasSteppedDrag) else { return previous }
                let next = position == resetPosition ? spec.reset : spec.value(at: position)
                if next != previous, spec.hasSteppedDrag || next == spec.reset ||
                    ControlDetents.reachesIndicator(from: spec.position(previous), to: spec.position(next),
                                                            at: indicators) {
                    TimelineSnapFeedback<Double>.pulse()
                }
                return next
            }))
            .onTapGesture(count: 2) { if enabled { commit(spec.reset) } }
            .focusable(spec.supportsArrowKeys && enabled)
            .onKeyPress(keys: [.upArrow, .rightArrow, .downArrow, .leftArrow], phases: [.down, .repeat]) { press in
                guard spec.supportsArrowKeys, enabled, !focused else { return .ignored }
                let direction: Double = press.key == .upArrow || press.key == .rightArrow ? 1 : -1
                commit(spec.adjusting(value, by: direction))
                return .handled
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(name)
            .accessibilityValue(displayedValue)
            .accessibilityHint(liveValue ?? "")
            .accessibilityActions {
                if indicator != nil, let openModulation {
                    Button("Show Modulation", action: openModulation.perform)
                }
            }
            .accessibilityAdjustableAction { direction in
                guard enabled else { return }
                let sign: Double
                switch direction {
                case .increment: sign = 1
                case .decrement: sign = -1
                @unknown default: return
                }
                commit(spec.adjusting(value, by: sign))
            }
            .help("\(name): \(displayedValue)")
    }

    private func commit(_ candidate: Double) {
        guard candidate != value else { return }
        if let spec, spec.step != nil || candidate == spec.reset {
            TimelineSnapFeedback<Double>.pulse()
        }
        submit(candidate)
    }

    private func updateReadout() {
        if !focused { draft = description(dragging ?? value) }
    }

    private func description(_ value: Double) -> String {
        if let readout { return readout.label(value) }
        if spec?.scale == .gain && value <= -1000 { return "−∞" }
        return value.formatted(.number.grouping(.never).precision(.fractionLength(0...3)))
    }
}
