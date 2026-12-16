import Foundation

/// Strip order and grouping follow the corresponding bodies in crates/unit-ui.
struct TimelineEffectLayout {
    // egui's 90-point strip slot contains its four-point gap.
    static let stripWidth: CGFloat = 86
    static let footerHeight: CGFloat = 18

    struct Strip: Identifiable {
        var id: String { title }
        let title: String
        let rows: [[String?]]
        let width: CGFloat?

        init(_ title: String, _ fields: String...) { self.init(title, columns: [fields.map(Optional.some)]) }

        init(_ title: String, columns: [[String?]], width: CGFloat? = nil) {
            self.title = title
            rows = columns
            self.width = width
        }
    }

    let type: String

    var before: [Strip] {
        switch type {
        case "daw.eq3", "daw.multiband-eq": []
        case "daw.filter": [.init("Cutoff", "shape", "frequency_hz", "q")]
        case "daw.auto-filter": [.init("Cutoff", "shape", "frequency_hz", "q"),
            .init("LFO", columns: [["wave", "rate_mode", "rate_hz"],
                                   ["strength_octaves", "sync_phase_degrees", "stereo_phase_degrees"]], width: 157)]
        case "daw.chorus": [.init("Chorus", "delay_ms", "depth", "feedback"),
                           .init("Motion", columns: [["rate_mode", "rate_hz"], ["stereo_phase_degrees", "voices"]], width: 157)]
        case "daw.compressor", "daw.expander": [.init(type == "daw.compressor" ? "Comp" : "Expand", "threshold_db", "ratio", "curve"),
                                                 .init("Response", "attack_ms", "release_ms", "knee_db")]
        case "daw.limiter": [.init("Limit", "input_db", "release_ms", "lookahead_ms")]
        case "daw.ott": []
        case "daw.multiband-compressor", "daw.exciter": []
        case "daw.transient-shaper": [.init("Shape", "attack_db", "pump_db", "sustain_db"), .init("Detector", "speed")]
        case "daw.drive": [.init("Drive", "volume_db", "gain", "tone"), .init("Color", "color_shape", "color_strength", "color_frequency_hz")]
        case "daw.drive-v2": [.init("Drive", "clip", "gain", "tone"), .init("Color", "color_shape", "color_strength", "color_frequency_hz")]
        case "daw.bitcrusher": [.init("Crush", "drive_db", "resolution_bits", "downsampling")]
        case "daw.saturator": [.init("Saturation", "shape", "clip_mode", "drive_db")]
        case "daw.direction-mixer": [.init("Stereo", "input", "direction_degrees", "spread")]
        case "daw.stereo-spread": [.init("Lower", "lower_intensity", "lower_frequency_hz"), .init("Upper", "upper_intensity", "upper_frequency_hz"), .init("Spread", "order")]
        case "daw.harmonic-lift": [.init("Input", "input_db", "quality")]
        case "daw.plate-reverb": [.init("Options", "hq", "gated", "dark"), .init("Reverb", "predelay_ms", "decay_seconds"),
                                  .init("High-pass", columns: [["highpass_hz", nil, "highpass_slope"]]),
                                  .init("Low-pass", columns: [["lowpass_hz", nil, "lowpass_slope"]]),
                                  .init("Drive", "drive_mode", "drive_db", "drive_tone")]
        case "daw.ambient-reverb": [.init("Options", "hq"), .init("Reverb", "decay_seconds", "bloom", "motion"),
                                    .init("High-pass", columns: [["tone", nil, "highpass_slope"]]),
                                    .init("Low-pass", columns: [["lowpass_hz", nil, "lowpass_slope"]])]
        case "daw.shimmer-reverb": [.init("Reverb", "size", "predelay_ms", "sync"), .init("Vowel", "vowel", "vowel_amount"),
                                    .init("Shimmer", columns: [["pitch_1", "amount_1"], ["pitch_2", "amount_2"]], width: 157),
                                    .init("Motion", "rate", "depth"), .init("Damping", "low_damp", "high_damp", "warm")]
        case "daw.loudness-meter": [.init("Options", "target", "hq", "continuous")]
        default: []
        }
    }

    var after: [Strip] {
        switch type {
        case "daw.multiband-eq": [.init("Out", "output_gain_db")]
        case "daw.chorus": [.init("Out", "width", "level_db", "dry_wet")]
        case "daw.plate-reverb", "daw.ambient-reverb": [.init("Out", "level_db", "width", "dry_wet")]
        case "daw.limiter": [.init("Out", "ceiling_db", "mode", "routing")]
        case "daw.compressor", "daw.expander", "daw.ott": [.init("Out", "level_db", "dry_wet", "detection")]
        case "daw.harmonic-lift": [.init("Maximizer", "drive", "push", "limit_db"), .init("Out", "level_db", "dry_wet")]
        case "daw.drive-v2": [.init("Out", "input_gain_db", "level_db", "dry_wet")]
        case "daw.bitcrusher": [.init("Output", "level_db", "dry_wet")]
        case "daw.transient-shaper": [.init("Out", "level_db", "dry_wet", "clip_mode")]
        case "daw.shimmer-reverb": [.init("Out", columns: [["level_db", nil, "dry_wet"]])]
        case "daw.filter", "daw.auto-filter", "daw.multiband-compressor", "daw.exciter", "daw.saturator":
            [.init("Out", "level_db", "dry_wet")]
        default: []
        }
    }

    func readout(_ field: String, spec: TimelineEffectKnobSpec?) -> TimelineEffectKnobReadout? {
        guard let spec else { return nil }
        func endpoint(_ value: Double) -> String {
            let magnitude = abs(value)
            let format = FloatingPointFormatStyle<Double>.number.locale(Locale(identifier: "en_US_POSIX"))
                .grouping(.never).precision(.fractionLength(0...2))
            let number = magnitude >= 1000 ? (magnitude / 1000).formatted(format) + "k" : magnitude.formatted(format)
            return (value < 0 ? "−" : "") + number
        }
        let lo = endpoint(spec.range.lowerBound)
        let hi = endpoint(spec.range.upperBound)
        if spec.scale == .frequency {
            return spec.range.lowerBound < 20 ? .decimal("Hz", digits: 2, min: lo, max: hi) : .frequency(lo, hi)
        }
        if spec.scale == .drive { return .drive(spec.range) }
        switch (type, field) {
        case ("daw.harmonic-lift", "gain_db"): return .decimal("dB", digits: 1, min: "0", max: "+24")
        case ("daw.harmonic-lift", "input_db"): return .decimal("dB", digits: 1, min: "−60", max: "+12")
        case ("daw.ambient-reverb", "tone"): return .ambientTone
        case ("daw.plate-reverb", "predelay_ms"): return .milliseconds(nil, nil)
        case ("daw.shimmer-reverb", "predelay_ms"): return .preDelay
        case ("daw.chorus", "feedback"): return .percentage("−80", "+80")
        case ("daw.chorus", "width"): return .percentage("0", "200")
        case ("daw.plate-reverb", "width"), ("daw.ambient-reverb", "width"),
             ("daw.ambient-reverb", "bloom"), ("daw.ambient-reverb", "motion"): return .percentage(nil, nil)
        case (_, "pitch_1"), (_, "pitch_2"): return .shimmerPitch
        case (_, "dry_wet"), (_, "mix"): return .mix
        case (_, "q"): return .decimal("Q", digits: 2, min: lo, max: hi)
        case (_, "ratio"): return .decimal(":1", digits: 1, min: "1:1", max: "20:1")
        case (_, "curve"): return .percentage("Exp", "Log")
        case ("daw.drive", "tone"), ("daw.drive-v2", "tone"): return .percentage("−", "+")
        case (_, "knee_db"): return .decimal("dB", digits: 1, min: "0", max: "24")
        case (_, "strength_octaves"): return .decimal("oct", digits: 1, min: lo, max: hi)
        case (_, "lower_intensity"), (_, "upper_intensity"): return .percentage("−100", "+100")
        case (_, "spread"): return .decimal("", digits: 2, min: lo, max: hi)
        case (_, "rate_hz"): return .decimal("Hz", digits: 2, min: lo, max: hi)
        case (_, "decay_seconds"): return .decimal("s", digits: 2)
        case (_, "resolution_bits"): return .decimal("bit", digits: 0, min: lo, max: hi)
        case (_, "downsampling"): return .decimal("×", digits: 0, min: lo, max: hi)
        case (_, "order"), (_, "voices"): return .decimal("", digits: 0, min: lo, max: hi)
        default:
            if spec.scale == .gain { return .gain }
            if field.hasSuffix("_db") {
                return .decimal("dB", digits: 1, min: lo, max: spec.range.upperBound > 0 ? "+" + hi : hi)
            }
            if field.hasSuffix("_hz") { return .frequency(lo, hi) }
            if field.hasSuffix("_ms") { return .milliseconds(lo, hi) }
            if field.hasSuffix("_degrees") { return .decimal("°", digits: 0, min: lo, max: "+" + hi) }
            return .percent
        }
    }

    func bandFields(index: Int) -> [[String?]] {
        switch type {
        case "daw.eq3": index == 1 ? [["gain_db"]] : [["gain_db", "frequency_hz", "q"]]
        case "daw.multiband-eq": [["mode", "frequency_hz", "gain_db", "q"]]
        case "daw.harmonic-lift": [["frequency_hz", "gain_db"]]
        case "daw.exciter": [["shape", "frequency_hz", "gain"], ["mode", "mix", "level_db"]]
        case "daw.multiband-compressor":
            [["threshold_db", "attack_ms", "knee_db", "detection"], ["ratio", "release_ms", "level_db", "reduction"]]
        case "daw.ott":
            [[index == 0 ? "low_frequency_hz" : index == 2 ? "high_frequency_hz" : nil, "input_db", "attack_ms"],
             ["depth", "output_db", "release_ms"]]
        default: []
        }
    }

    func bandWidth(index: Int) -> CGFloat { bandFields(index: index).count == 2 ? 157 : Self.stripWidth }

    func knob(_ field: String, band: Int?, values: [String: TimelineEffectValue] = [:]) -> TimelineEffectKnobSpec? {
        typealias Spec = TimelineEffectKnobSpec
        let gain = Spec(-1000...12, reset: 0, center: 0, scale: .gain)
        let percent = Spec(0...1, reset: 0)
        let frequency = Spec.frequency()
        func crossover(_ spec: Spec, before upper: String? = nil, after lower: String? = nil) -> Spec {
            let current = values[field]?.number ?? spec.reset
            let minimum = lower.flatMap { values[$0]?.number }.map { min(current, $0 + 1) } ?? spec.range.lowerBound
            let maximum = upper.flatMap { values[$0]?.number }.map { max(current, $0 - 1) } ?? spec.range.upperBound
            return spec.limited(to: max(spec.range.lowerBound, minimum)...min(spec.range.upperBound, maximum))
        }
        switch (type, field) {
        case (_, "level_db"), (_, "volume_db"), (_, "output_gain_db"), (_, "input_gain_db"): return gain
        case ("daw.harmonic-lift", "frequency_hz"):
            let bands = [20.0...250, 250...500, 500...2000, 2000...4000, 4000...6000, 6000...12000]
            let defaults = [135.0, 375, 1250, 3000, 5000, 9000]
            guard let band, bands.indices.contains(band) else { return nil }
            return .frequency(bands[band], reset: defaults[band])
        case ("daw.eq3", "frequency_hz"): return .frequency(reset: band == 0 ? 250 : 2500)
        case ("daw.stereo-spread", "lower_frequency_hz"): return crossover(.frequency(reset: 20), before: "upper_frequency_hz")
        case ("daw.stereo-spread", "upper_frequency_hz"): return crossover(.frequency(reset: 20_000), after: "lower_frequency_hz")
        case (_, "frequency_hz"), (_, "lower_frequency_hz"), (_, "upper_frequency_hz"): return frequency
        case (_, "color_frequency_hz"): return .frequency(250...2000, reset: 750)
        case ("daw.auto-filter", "q"), ("daw.filter", "q"), ("daw.eq3", "q"),
             ("daw.multiband-eq", "q"): return .resonance()
        case ("daw.harmonic-lift", "gain_db"): return .init(0...24)
        case (_, "gain_db"): return .init(-24...24, center: 0)
        case ("daw.harmonic-lift", "input_db"): return .init(-60...12)
        case ("daw.limiter", "input_db"): return .init(-24...24)
        case (_, "input_db"), (_, "output_db"): return .init(-24...24, center: 0)
        case (_, "ceiling_db"): return .init(-24...0, reset: -1)
        case (_, "limit_db"): return .init(-24...0)
        case ("daw.chorus", "delay_ms"): return .init(5...30, reset: 15)
        case ("daw.chorus", "feedback"): return .init(-0.8...0.8, center: 0)
        case ("daw.chorus", "rate_hz"): return .frequency(0.05...10, reset: 0.8)
        case (_, "rate_hz"): return .frequency(0.01...20, reset: 2)
        case ("daw.chorus", "stereo_phase_degrees"): return .init(-180...180, reset: 90, center: 0)
        case (_, "direction_degrees"), (_, "stereo_phase_degrees"), (_, "sync_phase_degrees"): return .init(-180...180, center: 0)
        case (_, "voices"): return .init(1...4, reset: 2, step: 1)
        case ("daw.chorus", "width"), (_, "spread"): return .init(0...2, reset: 1, center: 1)
        case (_, "threshold_db"): return .init(-60...0, reset: -18)
        case (_, "ratio"): return .init(1...20, reset: 4)
        case (_, "curve"), (_, "lower_intensity"), (_, "upper_intensity"): return .init(-1...1, center: 0)
        case (_, "attack_ms"): return .init(0.1...200, reset: 10, scale: .logarithmic)
        case ("daw.limiter", "release_ms"): return .init(1...2000, reset: 100, scale: .logarithmic)
        case (_, "release_ms"): return .init(10...2000, reset: 100, scale: .logarithmic)
        case (_, "knee_db"): return .init(0...24, reset: 6)
        case (_, "lookahead_ms"): return .init(0...10, reset: 1)
        case ("daw.ott", "low_frequency_hz"): return crossover(.frequency(20...2000, reset: 250), before: "high_frequency_hz")
        case ("daw.ott", "high_frequency_hz"): return crossover(.frequency(200...20_000, reset: 2500), after: "low_frequency_hz")
        case (_, "strength_octaves"): return .init(0...6, reset: 1)
        case ("daw.saturator", "drive_db"): return .drive(-36...36, step: 0.1)
        case ("daw.plate-reverb", "drive_db"): return .drive(0...12, reset: 2.4, step: 0.12)
        case ("daw.bitcrusher", "drive_db"): return .drive(0...24, step: 0.1)
        case (_, "attack_db"), (_, "sustain_db"): return .init(-12...12, center: 0)
        case (_, "pump_db"): return .init(0...12)
        case (_, "order"): return .init(2...12, reset: 8, step: 1)
        case (_, "resolution_bits"): return .init(1...24, reset: 24, step: 1)
        case (_, "downsampling"): return .init(1...40, reset: 1, step: 1)
        case (_, "pitch_1"), (_, "pitch_2"): return .init(-15...15, center: 0, step: 1)
        case ("daw.ambient-reverb", "decay_seconds"): return .init(1...60, reset: 7.5, scale: .logarithmic)
        case (_, "decay_seconds"): return .init(0.3...15, reset: 3, scale: .logarithmic)
        case ("daw.shimmer-reverb", "predelay_ms"): return .init(0...1000)
        case (_, "predelay_ms"): return .init(0...300)
        case (_, "highpass_hz"): return .frequency(20...1000, reset: 20)
        case (_, "lowpass_hz"): return .frequency(500...15_000, reset: 15_000)
        case ("daw.shimmer-reverb", "size"): return .init(0...1, reset: 0.75)
        case ("daw.shimmer-reverb", "rate"): return .init(0...1, reset: 0.390625)
        case ("daw.shimmer-reverb", "depth"): return .init(0...1, reset: 0.429688)
        case ("daw.shimmer-reverb", "dry_wet"): return .init(0...1, reset: 0.5)
        case (_, "dry_wet"), (_, "width"): return .init(0...1, reset: 1)
        case ("daw.exciter", "gain"): return .normalizedDrive(-36...36, stepDB: 0.36)
        case ("daw.drive", "gain"), ("daw.drive-v2", "gain"): return .normalizedDrive(0...36, reset: 0.2, stepDB: 0.36)
        case ("daw.harmonic-lift", "drive"): return .driveIntensity(step: 0.01)
        case (_, "gain"): return .init(0...1, reset: 0.2)
        case ("daw.ambient-reverb", "tone"): return .ambientFrequency()
        case ("daw.drive", "tone"), ("daw.drive-v2", "tone"): return .init(0...1, reset: 0.5, center: 0.5)
        case ("daw.ambient-reverb", "bloom"): return .init(0...1, reset: 0.5)
        case ("daw.ambient-reverb", "motion"): return .init(0...1, reset: 0.4975)
        case ("daw.chorus", "depth"): return .init(0...1, reset: 0.25)
        case ("daw.ott", "depth"): return .init(0...1, reset: 1)
        case ("daw.transient-shaper", "speed"): return .init(0...1, reset: 0.5)
        case (_, "tone"), (_, "color_strength"), (_, "drive_tone"): return .init(0...1, reset: 0.5)
        case (_, "depth"), (_, "speed"), (_, "push"), (_, "mix"), (_, "bloom"), (_, "motion"),
             (_, "size"), (_, "vowel"), (_, "vowel_amount"), (_, "amount_1"), (_, "amount_2"), (_, "rate"),
             (_, "low_damp"), (_, "high_damp"): return percent
        default: return nil
        }
    }
}
