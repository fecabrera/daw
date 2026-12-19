import Observation
import SwiftUI

struct ExportDialog: View {
#if os(iOS)
    private let fittedSheet = true
#else
    private let fittedSheet = false
#endif
    let project: SoundDeskProject
    let submit: (ExportSettings, ExportOptions) -> Void
    let cancel: () -> Void
    @State private var settings: ExportSettings
    @State private var bounds: ExportBounds
    @State private var shiftHeld = false
    private let endLimit: UInt64

    init(project: SoundDeskProject, settings: ExportSettings, bounds: ExportBounds,
         submit: @escaping (ExportSettings, ExportOptions) -> Void,
         cancel: @escaping () -> Void) {
        self.project = project
        self.submit = submit
        self.cancel = cancel
        _settings = State(initialValue: settings)
        _bounds = State(initialValue: bounds)
        endLimit = max(project.lastFrame, bounds.endFrame)
    }

    var body: some View {
        SoundDeskDocumentDialog(title: "Export Audio", action: "Export", cancel: cancel,
                               fittedSheet: fittedSheet,
                               enabled: bounds.startFrame < bounds.endFrame,
                               submit: { submit(settings, settings.options(bounds: bounds, projectRate: project.sampleRateHz)) }) {
#if os(iOS)
            ViewThatFits(in: .vertical) {
                settingsCard.fixedSize(horizontal: false, vertical: true)
                ScrollView {
                    settingsCard
                }
            }
#else
            Form {
                fields
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)
            .frame(height: 338)
            .onModifierKeysChanged(mask: .shift) { _, modifiers in shiftHeld = modifiers.contains(.shift) }
#endif
        }
        .onChange(of: settings.format) { _, _ in
            if let rate = settings.sampleRateHz, !settings.rates.contains(rate) { settings.sampleRateHz = nil }
        }
    }

    @ViewBuilder private var fields: some View {
        HStack {
            endpoint(start: true)
            Divider()
#if os(iOS)
                .frame(height: 24)
#endif
            endpoint(start: false)
        }
        Toggle("Include audio tail", isOn: $settings.includeTail)
        picker("Format", selection: $settings.format) {
            ForEach(ExportSettings.Format.allCases, id: \.self) { Text($0.title).tag($0) }
        }
        picker("Sample rate", selection: Binding(get: { settings.outputRate(project.sampleRateHz) },
                                                  set: { settings.sampleRateHz = $0 })) {
            ForEach(settings.rates, id: \.self) { Text(ProjectQuality.rateLabel($0)).tag($0) }
        }
        if settings.format == .wav {
            picker("Encoding", selection: $settings.wavEncoding) {
                Text("PCM 16-bit").tag(UInt32(16))
                Text("PCM 24-bit").tag(UInt32(24))
                Text("IEEE float 32-bit").tag(UInt32(32))
            }
        } else {
            picker("Bitrate", selection: settings.format == .aac ? $settings.aacBitrate : $settings.mp3Bitrate) {
                ForEach([128, 192, 256, 320] as [UInt32], id: \.self) { Text("\($0) kbps").tag($0) }
            }
            LabeledContent("Bitrate mode", value: settings.format == .aac ? "Variable (target bitrate)" : "Constant (CBR)")
        }
        picker("Channels", selection: $settings.mono) {
            Text("Stereo").tag(false)
            Text("Mono").tag(true)
        }
    }

    @ViewBuilder private func picker<Value: Hashable, Content: View>(
        _ title: String, selection: Binding<Value>, @ViewBuilder content: () -> Content
    ) -> some View {
        let control = Picker(title, selection: selection, content: content)
#if os(iOS)
        LabeledContent(title) {
            control.labelsHidden().pickerStyle(.menu)
        }
#else
        control
#endif
    }

#if os(iOS)
    private var settingsCard: some View {
        Group(subviews: fields) { rows in
            VStack(spacing: 0) {
                ForEach(rows) { row in
                    if row.id != rows.first?.id { Divider() }
                    row
                        .padding(.vertical, 4)
                        .frame(minHeight: 44)
                }
            }
            .padding(.horizontal, 12)
            .background(.primary.opacity(0.035), in: .rect(cornerRadius: 9))
            .overlay { RoundedRectangle(cornerRadius: 9).strokeBorder(.primary.opacity(0.07)) }
        }
        .padding(.horizontal, 20)
        .padding(.top, 12)
    }
#endif

    private func endpoint(start: Bool) -> some View {
        HStack(spacing: 6) {
            Text(start ? "Start" : "End")
            HStack(spacing: 0) {
                digit(start: start, bars: true)
                Text(".").accessibilityHidden(true)
                digit(start: start, bars: false)
            }
            .font(.body.monospacedDigit())
        }
        .frame(maxWidth: .infinity)
    }

    private func digit(start: Bool, bars: Bool) -> some View {
        let endpoint = start ? "Start" : "End"
        let units = bars ? "bar" : "beat"
        let format = bars ? "%04.0f" : "%02.0f"
        let limits = bounds.limits(start: start, projectEnd: endLimit)
        let clock = project.clock
        return TransportReadout(label: "\(endpoint) \(units)", value: start ? bounds.startFrame : bounds.endFrame,
                               shiftHeld: shiftHeld, commitsOnRelease: true) { frame in
            let position = clock.position(at: frame)
            return String(format: format, bars ? position.bar : position.beat)
        } adjusted: { frame, steps in
            min(limits.upperBound, max(limits.lowerBound, clock.shifted(frame, by: steps.rounded(.towardZero), bars: bars)))
        } update: { frame in
            if start { bounds.startFrame = frame } else { bounds.endFrame = frame }
        }
        .help("Drag to adjust the \(endpoint.lowercased()) \(units)")
    }
}

@Observable
final class ExportReport: Identifiable {
    let id = UUID()
    let url: URL
    let options: ExportOptions
    var finished = false
    var warnings: [String] = []
    var error: String?

    init(url: URL, options: ExportOptions) {
        self.url = url
        self.options = options
    }
}

struct ExportStatus: View {
    let report: ExportReport
    let progress: () -> Double
    let close: () -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("Export Status").font(.headline)
#if os(iOS)
                Text(report.url.lastPathComponent)
#else
                Text(report.url.path).textSelection(.enabled)
#endif
                Text(report.options.detail).foregroundStyle(.secondary)
                if report.finished {
                    if let error = report.error {
                        Text("Export failed").fontWeight(.semibold)
                        Text(error).textSelection(.enabled)
                    } else {
                        ProgressView(value: 1.0)
                        Text("Export complete").fontWeight(.semibold)
                    }
                    ForEach(Array(report.warnings.enumerated()), id: \.offset) { _, warning in
                        Text(warning).textSelection(.enabled)
                    }
                } else {
                    SwiftUI.TimelineView(.periodic(from: .now, by: 0.12)) { _ in
                        let value = progress()
                        if value < 0 { ProgressView("Preparing audio…") }
                        else {
                            ProgressView(value < 1 ? "Rendering and encoding audio…" : "Finalizing audio file…",
                                         value: min(value, 0.99))
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(20)
        }
        .frame(width: 490, height: 240)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if report.finished {
                VStack(spacing: 0) {
                    Divider()
                    Button(closeTitle, action: close)
                        .buttonStyle(.borderedProminent)
                        .keyboardShortcut(.defaultAction)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                        .padding(12)
                }
            }
        }
        .onExitCommand { if report.finished { close() } }
#if os(iOS)
        .interactiveDismissDisabled()
#else
        .interactiveDismissDisabled(!report.finished)
#endif
    }

    private var closeTitle: String {
#if os(iOS)
        if report.error == nil { return "Save to Files…" }
#endif
        return "Close"
    }
}
