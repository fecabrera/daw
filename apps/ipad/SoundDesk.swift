import SwiftUI
import UniformTypeIdentifiers
import AVFoundation

@MainActor
final class TouchFiles: NSObject, UIDocumentPickerDelegate {
    private static var active: TouchFiles?
    private var completion: ((URL?) -> Void)?
    private var temporary: URL?
    private static var presenter: UIViewController? {
        var root = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.rootViewController
        while let shown = root?.presentedViewController { root = shown }
        return root
    }

    static func choose(_ types: [UTType]) async -> URL? {
        guard let presenter, active == nil else { return nil }
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: types)
        let owner = TouchFiles()
        active = owner
        picker.delegate = owner
        return await withCheckedContinuation { continuation in
            owner.completion = { continuation.resume(returning: $0) }
            presenter.present(picker, animated: true)
        }
    }

    static func export(_ url: URL) {
        guard let presenter, active == nil else { return }
        let picker = UIDocumentPickerViewController(forExporting: [url], asCopy: true)
        let owner = TouchFiles()
        owner.temporary = url
        active = owner
        picker.delegate = owner
        presenter.present(picker, animated: true)
    }

    private func finish(_ url: URL?) {
        completion?(url)
        completion = nil
        if let temporary { try? FileManager.default.removeItem(at: temporary) }
        Self.active = nil
    }
    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { finish(nil) }
    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) { finish(urls.first) }
}

struct TouchMonitor: UIViewRepresentable {
    let moved: (CGPoint, CGPoint, Bool) -> Void
    let cancel: () -> Void
    func makeUIView(context: Context) -> GestureSurface { GestureSurface() }
    func updateUIView(_ view: GestureSurface, context: Context) {
        view.moved = moved
        view.cancel = cancel
    }
}

struct TouchZoom: UIViewRepresentable {
    let handle: (WorkspaceZoom.Action, CGPoint) -> Bool
    func makeUIView(context: Context) -> GestureSurface { GestureSurface() }
    func updateUIView(_ view: GestureSurface, context: Context) { view.zoom = handle }
}

final class GestureSurface: UIView, UIGestureRecognizerDelegate {
    var moved: ((CGPoint, CGPoint, Bool) -> Void)?
    var cancel: (() -> Void)?
    var zoom: ((WorkspaceZoom.Action, CGPoint) -> Bool)?
    private var start = CGPoint.zero
    private var recognizer: UIGestureRecognizer?
    override func didMoveToWindow() {
        super.didMoveToWindow()
        if let recognizer { recognizer.view?.removeGestureRecognizer(recognizer) }
        guard let window else { return }
        isUserInteractionEnabled = false
        let gesture: UIGestureRecognizer = zoom == nil
            ? UILongPressGestureRecognizer(target: self, action: #selector(track))
            : UIPinchGestureRecognizer(target: self, action: #selector(pinch))
        (gesture as? UILongPressGestureRecognizer)?.minimumPressDuration = 0.25
        gesture.delegate = self
        gesture.cancelsTouchesInView = false
        recognizer = gesture
        window.addGestureRecognizer(gesture)
    }
    override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
        let point = gesture.location(in: self)
        guard bounds.contains(point) else { return false }
        start = point
        return true
    }
    @objc private func pinch(_ gesture: UIPinchGestureRecognizer) {
        if zoom?(.time(gesture.scale), gesture.location(in: self)) == true { gesture.scale = 1 }
    }
    @objc private func track(_ gesture: UILongPressGestureRecognizer) {
        if gesture.state == .cancelled { cancel?(); return }
        moved?(start, gesture.location(in: self), gesture.state == .ended)
    }
}

extension View {
    func onExitCommand(perform action: @escaping () -> Void) -> some View {
        onKeyPress(.escape) { action(); return .handled }
    }
}

// Touch has no on-screen cursor. Hover feedback stays system-managed on iPad.
enum PointerStyle { case `default`, grabIdle }
extension View {
    func pointerStyle(_ style: PointerStyle?) -> some View { self }
}

#if targetEnvironment(simulator)
@MainActor enum TouchWorkflow {
    // iPad windowing can ignore geometry requests. Lay out the same live editor
    // at the transposed dimensions for the wide toolbar capture.
    private static func captureLandscape(in folder: URL) async throws {
        guard let window = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first,
              let view = window.rootViewController?.view else { throw CocoaError(.featureUnsupported) }
        let original = view.bounds
        defer {
            view.bounds = original
            view.layoutIfNeeded()
        }
        let size = CGSize(width: original.height, height: original.width)
        view.bounds = CGRect(origin: .zero, size: size)
        view.layoutIfNeeded()
        try await Task.sleep(for: .milliseconds(500))
        guard view.bounds.size == size else { throw CocoaError(.featureUnsupported) }
        let format = UIGraphicsImageRendererFormat()
        format.scale = window.traitCollection.displayScale
        let renderer = UIGraphicsImageRenderer(size: size, format: format)
        let data = renderer.pngData { _ in
            view.drawHierarchy(in: view.bounds, afterScreenUpdates: true)
        }
        try data.write(to: folder.appending(path: "timeline-landscape.png"), options: .atomic)
    }

    static func check(_ playback: SoundDeskPlayback, project: SoundDeskProject,
                      transport: (TransportCommand) -> Void, history: (Bool) -> Void,
                      gain: (Double) -> Void, switchPage: (String) -> Void,
                      showMIDIVelocityLane: () async throws -> Void,
                      previewEditorPlayhead: (UInt64?) -> Void,
                      groupGutter: (TimelineGroupGutterStage) throws -> Void,
                      checkMixerDivider: () -> Bool,
                      showEffect: (String, UUID) -> Void,
                      editEffect: (EffectEdit, UUID) -> Void,
                      effectEditsIdle: () -> Bool,
                      catalogDrop: (CatalogKind, (String) async throws -> Void) async throws -> Void,
                      clipRelease: ((String) async throws -> Void) async throws -> Void,
                      projectActions: ProjectToolbarActions) async {
        let folder = URL.documentsDirectory
        func capture(_ name: String) async throws {
            try await Task.sleep(for: .seconds(1))
            try Data(name.utf8).write(to: folder.appending(path: "stage"), options: .atomic)
            for _ in 0..<300 {
                if FileManager.default.fileExists(atPath: folder.appending(path: name + ".done").path) { return }
                try await Task.sleep(for: .milliseconds(100))
            }
            throw CocoaError(.fileReadUnknown)
        }
        func waitForGrouping(_ grouped: Bool) async throws {
            for _ in 0..<100 {
                if try await playback.loadDocument().tracks.contains(where: { $0.kind == "group" }) == grouped {
                    return
                }
                try await Task.sleep(for: .milliseconds(50))
            }
            throw AudioPreferences.Error(message: "Timeline gutter fixture did not finish grouping.")
        }
        do {
            try await capture("timeline")
            try await captureLandscape(in: folder)
            projectActions.settings()
            try await capture("project-settings")
            projectActions.dismissDialog()
            try await Task.sleep(for: .milliseconds(500))
            projectActions.export()
            try await capture("export-settings")
            projectActions.dismissDialog()
            try await Task.sleep(for: .milliseconds(500))
            projectActions.setAppSettingsVisible(true)
            for page in AppSettingsPage.allCases {
                projectActions.selectAppSettingsPage(page)
                let name = page == .appearance ? "app-settings" : "app-settings-\(page.title.lowercased())"
                try await capture(name)
            }
            projectActions.selectAppSettingsPage(.appearance)
            projectActions.setAppSettingsVisible(false)
            try await Task.sleep(for: .milliseconds(500))
            transport(.play)
            for _ in 0..<100 {
                if playback.status.frame > 0 && playback.meter().heldLeft > 0 { break }
                try await Task.sleep(for: .milliseconds(80))
            }
            guard playback.status.frame > 0, playback.meter().heldLeft > 0 else { throw CocoaError(.fileReadCorruptFile) }
            gain(-6)
            switchPage("mixer")
            try await capture("mixer")
            guard playback.status.can_undo else { throw CocoaError(.fileReadCorruptFile) }
            transport(.stop)
            history(false)
            for _ in 0..<100 {
                if playback.status.can_redo { break }
                try await Task.sleep(for: .milliseconds(50))
            }
            guard playback.status.can_redo else { throw CocoaError(.fileReadCorruptFile) }
            let snapshot = try await playback.loadDocument()
            guard snapshot.master.gainDb == project.master.gainDb else { throw CocoaError(.fileReadCorruptFile) }
            try await capture("history-undone")
            history(true)
            for _ in 0..<100 {
                if playback.status.can_undo && !playback.status.can_redo { break }
                try await Task.sleep(for: .milliseconds(50))
            }
            let redone = try await playback.loadDocument()
            guard redone.master.gainDb == -6 else { throw CocoaError(.fileReadCorruptFile) }
            try await capture("history-redone")
            switchPage("timeline")
            let manifest = folder.appending(path: "WorkflowDemo/project.json")
            guard try await SoundDeskProject.load(manifest).master.gainDb == project.master.gainDb else {
                throw AudioPreferences.Error(message: "The toolbar Save fixture must start with an unsaved gain edit.")
            }
            projectActions.save()
            var savedGain = project.master.gainDb
            for _ in 0..<100 {
                savedGain = try await SoundDeskProject.load(manifest).master.gainDb
                if savedGain == redone.master.gainDb { break }
                try await Task.sleep(for: .milliseconds(50))
            }
            guard savedGain == redone.master.gainDb else {
                throw AudioPreferences.Error(message: "Toolbar Save did not write the gain edit to the open project.")
            }
            try await capture("toolbar-save")
            history(false)
            for _ in 0..<100 {
                if playback.status.can_redo { break }
                try await Task.sleep(for: .milliseconds(50))
            }
            let restored = try await playback.loadDocument()
            guard restored.master.gainDb == project.master.gainDb else { throw CocoaError(.fileReadCorruptFile) }
            let file = folder.appending(path: "Demo.wav")
            let options = ExportOptions(sampleRateHz: project.sampleRateHz,
                                                bounds: .init(startFrame: 0, endFrame: project.lastFrame))
            _ = try await playback.document(.init(operation: .export, path: file.path, overwrite: false, options: options))
            _ = try await playback.saveAs(parent: folder, name: "Saved Demo")
            switchPage("instrument")
            try await capture("instrument")
            switchPage("mixer-inputs")
            try await capture("mixer-inputs")
            switchPage("mixer-resize-before")
            try await capture("mixer-resize-before")
            guard checkMixerDivider() else {
                throw AudioPreferences.Error(message: "The Mixer divider must accept touches over a visible source strip and Master.")
            }
            switchPage("mixer-resize-after")
            try await capture("mixer-resize-after")
            switchPage("timeline-track-height-42")
            try await capture("timeline-track-height-42")
            switchPage("timeline-track-height-22")
            try await capture("timeline-track-height-22")
            try groupGutter(.prepare)
            try await waitForGrouping(true)
            try await capture("timeline-group-gutter-before")
            let membership = try await playback.loadDocument().tracks.map(\.groupId)
            try groupGutter(.hold)
            try await capture("timeline-group-gutter-hold")
            try groupGutter(.outside)
            try await capture("timeline-group-gutter-outside")
            try groupGutter(.enter)
            try await capture("timeline-group-gutter-enter")
            try groupGutter(.leave)
            try await capture("timeline-group-gutter-leave")
            guard try await playback.loadDocument().tracks.map(\.groupId) == membership else {
                throw AudioPreferences.Error(message: "Timeline group preview changed project membership.")
            }
            try groupGutter(.finish)
            try await waitForGrouping(false)
            switchPage("timeline")
            let effects = ["daw.drive-v2", "daw.multiband-eq", "daw.harmonic-lift", "daw.multiband-compressor"]
            guard project.tracks.count >= effects.count else { throw CocoaError(.fileReadCorruptFile) }
            for (effect, track) in zip(effects, project.tracks) {
                func installedEffect() async throws -> SoundDeskProject.Effect? {
                    let updated = try await playback.loadDocument()
                    return updated.tracks.first { $0.id == track.id }?.effects?.first { $0.unit.typeId == effect }
                }
                showEffect(effect, track.id)
                var installed = try await installedEffect()
                for _ in 0..<100 where installed == nil {
                    try await Task.sleep(for: .milliseconds(50))
                    installed = try await installedEffect()
                }
                guard let installed else { throw CocoaError(.fileReadCorruptFile) }
                if effect == "daw.multiband-compressor" {
                    var count = installed.unit.state["bands"]?.array?.count ?? 0
                    while count < 9 {
                        for _ in 0..<100 where !effectEditsIdle() {
                            try await Task.sleep(for: .milliseconds(50))
                        }
                        guard effectEditsIdle() else {
                            throw AudioPreferences.Error(message: "The previous compressor edit is still pending.")
                        }
                        editEffect(.init(operation: .addBand, id: installed.id), track.id)
                        var updated = count
                        for _ in 0..<100 where updated <= count {
                            try await Task.sleep(for: .milliseconds(50))
                            updated = try await installedEffect()?.unit.state["bands"]?.array?.count ?? 0
                        }
                        guard updated > count else {
                            throw AudioPreferences.Error(message: "The compressor did not add band \(count + 1).")
                        }
                        count = updated
                    }
                    try await capture("multiband-compressor-nine-bands")
                    continue
                }
                let field: String
                let option: String
                let isBand = effect == "daw.multiband-eq"
                switch effect {
                case "daw.drive-v2": (field, option) = ("clip", "tube")
                case "daw.multiband-eq": (field, option) = ("mode", "HighPass4")
                default: (field, option) = ("quality", "hq")
                }
                let bandId = installed.unit.state["bands"]?.array?.first?.object?["id"]?.choice.flatMap(UUID.init(uuidString:))
                editEffect(.init(operation: .parameter, id: installed.id, band: isBand ? 0 : nil,
                                 bandId: isBand ? bandId : nil, field: field, value: .choice(option)), track.id)
                var activeOption: String?
                for _ in 0..<100 {
                    let state = try await installedEffect()?.unit.state
                    activeOption = isBand ? state?["bands"]?.array?.first?.object?[field]?.choice : state?[field]?.choice
                    if activeOption == option { break }
                    try await Task.sleep(for: .milliseconds(50))
                }
                guard activeOption == option else { throw CocoaError(.fileReadCorruptFile) }
                try await capture(effect)
            }
            switchPage("timeline-clip-options")
            try await capture("timeline-clip-options")
            switchPage("timeline-audio-editor")
            try await capture("timeline-audio-editor")
            switchPage("mixer-effect-stack")
            try await capture("mixer-effect-stack")
            try await showMIDIVelocityLane()
            try await capture("timeline-midi-editor")
            previewEditorPlayhead(12_000)
            try await capture("timeline-midi-editor-playhead-preview")
            previewEditorPlayhead(nil)
            for kind in [CatalogKind.effects, .chords, .sources, .components] {
                try await catalogDrop(kind, capture)
            }
            try await clipRelease(capture)
            TouchFiles.export(file)
            try await capture("export")
        } catch {
            try? Data(String(describing: error).utf8).write(to: folder.appending(path: "failure"))
        }
    }
}
#endif

// Observe touch metadata without competing with the editor's drag and tap gestures.
struct TouchInput: UIGestureRecognizerRepresentable {
    func makeUIGestureRecognizer(context: Context) -> Observer {
        let observer = Observer()
        observer.cancelsTouchesInView = false
        observer.delaysTouchesEnded = false
        return observer
    }

    func handleUIGestureRecognizerAction(_ recognizer: Observer, context: Context) {}

    final class Observer: UIGestureRecognizer {
        override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
        override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
            record(touches, event, .leftMouseDown)
        }
        override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
            record(touches, event, .leftMouseDown)
        }
        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
            record(touches, event, .leftMouseUp)
            state = .failed
        }
        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
            SoundDeskInput.event = nil
            SoundDeskInput.shared.modifiers = []
            state = .failed
        }
        private func record(_ touches: Set<UITouch>, _ event: UIEvent, _ type: SoundDeskEvent.Kind) {
            guard let touch = touches.first else { return }
            var flags: EventModifiers = []
            if event.modifierFlags.contains(.alternate) { flags.insert(.option) }
            if event.modifierFlags.contains(.shift) { flags.insert(.shift) }
            if event.modifierFlags.contains(.command) { flags.insert(.command) }
            if SoundDeskInput.shared.modifiers != flags { SoundDeskInput.shared.modifiers = flags }
            SoundDeskInput.event = SoundDeskEvent(type: type, timestamp: touch.timestamp, clickCount: touch.tapCount,
                                                modifierFlags: flags, isARepeat: false)
        }
    }
}

enum AppSettingsPage: String, CaseIterable {
    case appearance = "Appearance"
    case audio = "Audio"
    case midi = "MIDI"
    case recording = "Recording"

    var title: String { rawValue }
}

struct ProjectToolbarActions {
    let new: () -> Void
    let open: () -> Void
    let save: () -> Void
    let settings: () -> Void
    let export: () -> Void
    let fileMenu: AnyView
    let moreFileActions: AnyView
    let dismissDialog: () -> Void
    let setAppSettingsVisible: (Bool) -> Void
    let selectAppSettingsPage: (AppSettingsPage) -> Void
    let canReplace: Bool
    let canSave: Bool
}

extension EnvironmentValues {
    @Entry var projectToolbarActions: ProjectToolbarActions?
}

// Keep the controls in each group together. Only the first row shares space
// with the window controls. A narrow window gets additional rows as needed.
struct TouchToolbarLayout: Layout {
    struct TrailingGroup: LayoutValueKey {
        static let defaultValue = false
    }

    struct FitsRemainingWidth: LayoutValueKey {
        static let defaultValue = false
    }

    let windowed: Bool
    var gap: CGFloat = 10
    private var inset: CGFloat { windowed ? 64 : 0 }

    private func rows(_ subviews: Subviews, width: CGFloat) -> [[CGSize]] {
        var sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        var total = sizes.reduce(inset - gap) { $0 + $1.width + gap }
        if total > width, let last = sizes.indices.last, subviews[last][FitsRemainingWidth.self] {
            let leadingWidth = total - sizes[last].width
            sizes[last] = subviews[last].sizeThatFits(.init(width: max(0, width - leadingWidth), height: nil))
            total = leadingWidth + sizes[last].width
        }
        if total <= width { return [sizes] }
        // Prefer the most even split that keeps every group visible.
        var bestWidth = width
        var split: Int?
        var leading = inset - gap
        for index in sizes.indices.dropLast() {
            leading += sizes[index].width + gap
            let widest = max(leading, total - leading - gap)
            if widest <= bestWidth {
                bestWidth = widest
                split = index + 1
            }
        }
        if let split { return [Array(sizes[..<split]), Array(sizes[split...])] }
        var result: [[CGSize]] = [[]]
        var x = inset
        for size in sizes {
            if x + size.width > width, !result[result.count - 1].isEmpty {
                result.append([])
                x = 0
            }
            result[result.count - 1].append(size)
            x += size.width + gap
        }
        return result
    }

    private func height(_ row: [CGSize]) -> CGFloat {
        max(44, (row.map(\.height).max() ?? 0) + 8)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? subviews.reduce(CGFloat.zero) { $0 + $1.sizeThatFits(.unspecified).width + gap }
        return CGSize(width: width, height: rows(subviews, width: width).reduce(0) { $0 + height($1) })
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        var index = 0
        for (number, row) in rows(subviews, width: bounds.width).enumerated() {
            let h = height(row)
            var x = bounds.minX + (number == 0 ? inset : 0)
            for size in row {
                if subviews[index][TrailingGroup.self] {
                    x = max(x, bounds.maxX - size.width)
                }
                subviews[index].place(at: CGPoint(x: x, y: y + h / 2), anchor: .leading,
                                      proposal: ProposedViewSize(size))
                x += size.width + gap
                index += 1
            }
            y += h
        }
    }
}
