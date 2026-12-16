import SwiftUI

struct TimelineSidechainControls: View {
    private static let stripWidth = TimelineEffectLayout.stripWidth
    private static let mappingWidth: CGFloat = 157
    private static let responseWidth: CGFloat = 266
    private static let gap = TimelineUnitStyle.stripGap
    static let width = 2 * stripWidth + mappingWidth + responseWidth + 3 * gap

    let route: UUID
    let source: UUID
    let settings: [String: TimelineEffectValue]
    let background: Color
    let accent: Color
    let railColor: Color
    let playback: TimelinePlayback
    let live: Bool
    let editable: Bool
    let liveEdit: TimelineEffectKnobEdit<[String: TimelineEffectValue]>
    let edit: ([String: TimelineEffectValue]) -> Void

    @State private var mappingPreview: [String: TimelineEffectValue]?

    var body: some View {
        HStack(spacing: Self.gap) {
            strip(width: Self.stripWidth, footer: { TimelineStripLabel(title: "Detector") }) {
                picker("Tap", field: "tap", options: [("pre_fader", "Pre-fader"), ("post_fader", "Post-fader")])
                picker("Channel", field: "channel", options: [
                    ("stereo", "Stereo"), ("left", "Left"), ("right", "Right"), ("mid", "Mid"), ("side", "Side")
                ])
                TimelineEffectChoice(name: "Detection mode", labels: ["Peak", "RMS"],
                                     selection: settings["detector"]?.choice == "rms" ? 1 : 0,
                                     style: .twoWay, accent: accent, railColor: railColor, stripControl: true,
                                     knobSize: TimelineKnobFace.regularSize,
                                     liveEdit: liveEdit.map { updated("detector", to: .choice($0 == 0 ? "peak" : "rms")) }) {
                    change("detector", to: .choice($0 == 0 ? "peak" : "rms"))
                }
                .disabled(!editable)
            }
            filter
            mapping
            strip(width: Self.responseWidth, footer: { TimelineStripLabel(title: "Response") }) {
                TimelineSidechainResponse(route: route, source: source, settings: mappingPreview ?? settings,
                                          accent: accent, background: background.mix(with: railColor, by: 0.25),
                                          playback: playback, live: live)
                    .id(source)
                    .frame(height: 3 * TimelineUnitStyle.regularRowHeight + 2 * TimelineUnitStyle.regularRowSpacing)
            }
        }
        .onChange(of: settings) { _, _ in mappingPreview = nil }
        .onChange(of: liveEdit.pending) { _, pending in if !pending { mappingPreview = nil } }
    }

    private var filter: some View {
        let filterOn = settings["filter"]?.flag == true
        let high = numberValue("high_pass_hz", default: 30)
        let low = numberValue("low_pass_hz", default: 20_000)
        let highMaximum = max(high, low - 0.1)
        let lowMinimum = min(low, high + 0.1)
        return strip(width: Self.stripWidth, footer: {
            HStack(spacing: 7) {
                TimelineStripPowerButton(title: "Filter", enabled: filterOn) { change("filter", to: .flag(!filterOn)) }
                    .timelineStripDragControl()
                    .disabled(!editable)
                TimelineStripLabel(title: "Filter", active: filterOn)
            }
        }) {
            let highPass = TimelineEffectKnobSpec.frequency(reset: 30, editRange: 20...highMaximum)
            let lowPass = TimelineEffectKnobSpec.frequency(reset: 20_000, editRange: lowMinimum...20_000)
            number("High-pass", field: "high_pass_hz", spec: highPass, readout: .audioFrequency)
                .disabled(!filterOn || highMaximum == 20)
            number("Low-pass", field: "low_pass_hz", spec: lowPass, readout: .audioFrequency)
                .disabled(!filterOn || lowMinimum == 20_000)
        }
    }

    private var mapping: some View {
        let lower = numberValue("lower_db", default: -36)
        let upper = numberValue("upper_db", default: -6)
        let inverted = settings["invert"]?.flag == true
        return strip(width: Self.mappingWidth, footer: {
            TimelineStripLabel(title: "Mapping")
                .overlay(alignment: .trailing) {
                    Button { change("invert", to: .flag(!inverted)) } label: {
                        Text("I").font(.system(size: 10, weight: .medium))
                            .frame(width: TimelineEffectLayout.footerHeight, height: TimelineEffectLayout.footerHeight)
                            .background(inverted ? accent.opacity(0.28) : .primary.opacity(0.07),
                                        in: .rect(cornerRadius: TimelineUnitStyle.stripCornerRadius))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Invert")
                    .accessibilityAddTraits(inverted ? .isSelected : [])
                    .help(inverted ? "Invert: On" : "Invert: Off")
                    .timelineStripDragControl()
                    .disabled(!editable)
                    .alignmentGuide(.trailing) { $0[.leading] - 5 }
                }
        }) {
            HStack(spacing: 0) {
                number("Lower input", field: "lower_db", range: -120...max(lower, upper - 0.1),
                       reset: -36, readout: .decimal("dB", digits: 1), previewsMapping: true)
                number("Upper input", field: "upper_db", range: min(upper, lower + 0.1)...24,
                       reset: -6, readout: .decimal("dB", digits: 1), previewsMapping: true)
            }
            HStack(spacing: 0) {
                number("Attack", field: "attack_ms", range: 0...10_000, reset: 5, readout: .envelopeTime)
                number("Release", field: "release_ms", range: 0...10_000, reset: 120, readout: .envelopeTime)
            }
            picker("Curve", field: "curve", options: [("decibels", "dB"), ("amplitude", "Amplitude")])
                .frame(width: Self.stripWidth - 16)
        }
    }

    private func strip<Footer: View, Controls: View>(width: CGFloat, @ViewBuilder footer: () -> Footer,
                                                    @ViewBuilder controls: () -> Controls) -> some View {
        VStack(spacing: 0) {
            VStack(spacing: 0, content: controls)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                .padding(.horizontal, 8)
                .padding(.top, 6)
            footer().timelineStripFooter()
        }
        .timelineStripSurface(width: width, background: background)
    }

    private func number(_ name: String, field: String, range: ClosedRange<Double>, reset: Double,
                        readout: TimelineEffectKnobReadout, previewsMapping: Bool = false) -> some View {
        let canMove = range.lowerBound < range.upperBound
        let paintRange = canMove ? range : range.lowerBound...(range.upperBound + 1)
        return number(name, field: field, spec: .init(paintRange, reset: reset, step: 0.1),
                      readout: readout, previewsMapping: previewsMapping)
            .disabled(!canMove)
    }

    private func number(_ name: String, field: String, spec: TimelineEffectKnobSpec,
                        readout: TimelineEffectKnobReadout, previewsMapping: Bool = false) -> some View {
        let value = numberValue(field, default: spec.reset)
        let knobEdit = TimelineEffectKnobEdit<Double>(session: liveEdit.session, pending: liveEdit.pending, preview: { draft in
            let next = draft.map { updated(field, to: .number($0)) }
            if previewsMapping { mappingPreview = next }
            liveEdit.preview(next)
        }, commit: { next in
            liveEdit.commit(updated(field, to: .number(next)))
        })
        return TimelineEffectNumber(name: name, value: value, spec: spec,
                                    accent: accent, railColor: railColor, readout: readout,
                                    stripControl: true, showsEndpoints: spec.scale == .frequency,
                                    liveEdit: knobEdit) { change(field, to: .number($0)) }
            .frame(maxWidth: .infinity)
            .frame(height: TimelineUnitStyle.rowPitch, alignment: .top)
            .disabled(!editable)
    }

    private func picker(_ name: String, field: String, options: [(id: String, label: String)]) -> some View {
        let selected = settings[field]?.choice
        return TimelineModulationSelector(title: name, value: options.first { $0.id == selected }?.label ?? options[0].label) {
            ForEach(options, id: \.id) { option in
                Button(option.label) { change(field, to: .choice(option.id)) }
            }
        }
        .disabled(!editable)
    }

    private func numberValue(_ field: String, default value: Double) -> Double { settings[field]?.number ?? value }

    private func change(_ field: String, to value: TimelineEffectValue) {
        let next = updated(field, to: value)
        if next != settings { edit(next) }
    }

    private func updated(_ field: String, to value: TimelineEffectValue) -> [String: TimelineEffectValue] {
        var next = settings
        next[field] = value
        return next
    }
}
