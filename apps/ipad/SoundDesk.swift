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

struct TouchViewportNavigation: UIViewRepresentable {
    enum Scope: Equatable { case pianoRoll, timeline }
    typealias ClipDrag = (CGPoint, WorkspaceZoom.TouchPhase) -> Void

    let scope: Scope
    let top: CGFloat
    var bottom: CGFloat? = nil
    var leading: CGFloat = 0
    var selectionLeading: CGFloat = 0
    let enabled: () -> Bool
    var clipDragAt: ((CGPoint) -> ClipDrag?)? = nil
    let pan: (CGPoint, WorkspaceZoom.TouchPhase) -> Void
    let zoom: (Double, CGPoint) -> Void
    let select: (CGPoint, WorkspaceZoom.TouchPhase) -> Void
#if targetEnvironment(simulator)
    var workflowViewport: (() -> (offset: CGPoint, zoom: Double, selectionCount: Int)?)? = nil
#endif

    func makeUIView(context: Context) -> Surface { Surface() }

    func updateUIView(_ view: Surface, context: Context) {
        view.navigation = self
    }

    final class Surface: UIView, UIGestureRecognizerDelegate {
        var navigation: TouchViewportNavigation?
        private var panStart: CGPoint?
        private var panActive = false
        private var clipDrag: ClipDrag?
        private lazy var pan: UIPanGestureRecognizer = {
            let gesture = UIPanGestureRecognizer(target: self, action: #selector(panned))
            gesture.maximumNumberOfTouches = 1
            // A swipe exceeds the hold's movement limit before pan recognition.
            gesture.require(toFail: hold)
            return gesture
        }()
        private lazy var pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        private lazy var hold: UILongPressGestureRecognizer = {
            let gesture = UILongPressGestureRecognizer(target: self, action: #selector(held))
            gesture.minimumPressDuration = 0.2
            gesture.allowableMovement = 6
            return gesture
        }()

        override func didMoveToWindow() {
            super.didMoveToWindow()
            isUserInteractionEnabled = false
            for gesture in [pan, pinch, hold] as [UIGestureRecognizer] {
                gesture.view?.removeGestureRecognizer(gesture)
                gesture.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
                gesture.delegate = self
                window?.addGestureRecognizer(gesture)
            }
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            let point = touch.location(in: window)
            guard acceptsTouch(at: point, selecting: gesture === hold) else { return false }
            if gesture === pan { panStart = convert(point, from: window) }
            return true
        }

        func acceptsTouch(at point: CGPoint, selecting: Bool = false) -> Bool {
            guard !SoundDeskInput.modal, !SoundDeskInput.sheet, navigation?.enabled() == true,
                  let window, let navigation,
                  !PinnedHorizontalRail.ownsTouch(in: window.hitTest(point, with: nil)) else { return false }
            let local = convert(point, from: window)
            let left = selecting ? max(navigation.leading, navigation.selectionLeading) : navigation.leading
            guard bounds.contains(local), local.y >= bounds.minY + navigation.top,
                  local.y < (navigation.bottom ?? bounds.maxY), local.x >= bounds.minX + left else { return false }
            var ancestor = superview
            while let view = ancestor {
                if view.clipsToBounds && !view.bounds.contains(view.convert(point, from: window)) { return false }
                ancestor = view.superview
            }
            return true
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer,
                               shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            // Let navigation classify direct touches before SwiftUI can start an edit.
            other !== pan && other !== pinch && other !== hold && other.view !== window
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer,
                               shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
            (gesture === pan && other === pinch) || (gesture === pinch && other === pan)
        }

        @objc private func panned() {
            guard pinch.state != .began, pinch.state != .changed,
                  !SoundDeskInput.modal, !SoundDeskInput.sheet else {
                trackPan(at: pan.location(in: self), translation: .zero, phase: .cancelled)
                return
            }
            if let phase = phase(of: pan) {
                trackPan(at: pan.location(in: self), translation: pan.translation(in: self), phase: phase)
            }
        }

        func trackPan(at point: CGPoint, translation: CGPoint, phase: WorkspaceZoom.TouchPhase) {
            if phase == .began {
                // Keep the target under the initial touch for the life of the gesture.
                clipDrag = navigation?.clipDragAt?(panStart ?? point)
                panActive = true
            }
            guard panActive else { return }
            if let clipDrag { clipDrag(point, phase) }
            else { navigation?.pan(translation, phase) }
            if phase == .ended || phase == .cancelled {
                panActive = false
                panStart = nil
                clipDrag = nil
            }
        }

        @objc private func pinched() {
            guard pinch.state == .began || pinch.state == .changed,
                  !SoundDeskInput.modal, !SoundDeskInput.sheet,
                  pinch.scale.isFinite, pinch.scale > 0 else { return }
            trackPan(at: pinch.location(in: self), translation: .zero, phase: .cancelled)
            navigation?.zoom(pinch.scale, pinch.location(in: self))
            pinch.scale = 1
        }

        @objc private func held() {
            let point = hold.location(in: self)
            if SoundDeskInput.modal || SoundDeskInput.sheet {
                navigation?.select(point, .cancelled)
                return
            }
            if let phase = phase(of: hold) { navigation?.select(point, phase) }
        }

        private func phase(of gesture: UIGestureRecognizer) -> WorkspaceZoom.TouchPhase? {
            switch gesture.state {
            case .began: .began
            case .changed: .changed
            case .ended: .ended
            case .cancelled, .failed: .cancelled
            default: nil
            }
        }
    }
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
    enum MIDIViewportStage { case close, reopen, audio, midi }
    enum EditorViewportStage { case prepareBeat, show(String), close, move(String) }

    static func touchSurface(_ scope: TouchViewportNavigation.Scope) -> TouchViewportNavigation.Surface? {
        func surface(in view: UIView) -> TouchViewportNavigation.Surface? {
            if let input = view as? TouchViewportNavigation.Surface, input.navigation?.scope == scope { return input }
            return view.subviews.lazy.compactMap { surface(in: $0) }.first
        }
        let window = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
        return window.flatMap { surface(in: $0) }
    }

    private static func checkPianoRollNavigation(_ capture: (String) async throws -> Void,
                                                 show: (MIDIViewportStage) -> Void) async throws {
        guard let input = touchSurface(.pianoRoll), let window = input.window, let navigation = input.navigation,
              let read = navigation.workflowViewport, let before = read() else {
            throw AudioPreferences.Error(message: "The MIDI editor touch viewport was unavailable.")
        }
        let point = CGPoint(x: input.bounds.midX, y: input.bounds.midY)
        let ruler = CGPoint(x: point.x, y: navigation.top / 2)
        guard input.acceptsTouch(at: input.convert(point, to: window)),
              !input.acceptsTouch(at: input.convert(ruler, to: window)) else {
            throw AudioPreferences.Error(message: "The piano-roll touch bounds did not exclude the ruler.")
        }
        let selectionStart = CGPoint(x: navigation.selectionLeading + 1, y: navigation.top + 1)
        let selectionEnd = CGPoint(x: input.bounds.maxX - 1, y: input.bounds.maxY - 1)
        guard input.acceptsTouch(at: input.convert(selectionStart, to: window), selecting: true) else {
            throw AudioPreferences.Error(message: "The MIDI editor did not accept a hold in the note grid.")
        }
        navigation.select(selectionStart, .began)
        navigation.select(selectionEnd, .changed)
        try await capture("timeline-midi-editor-selecting")
        navigation.select(selectionEnd, .ended)
        guard let selected = read(), selected.selectionCount > before.selectionCount,
              selected.offset == before.offset, selected.zoom == before.zoom else {
            throw AudioPreferences.Error(message: "The MIDI editor did not select notes without moving the viewport.")
        }
        navigation.zoom(2, point)
        try await capture("timeline-midi-editor-pinched")
        guard let zoomed = read(), zoomed.zoom > before.zoom, zoomed.offset.x > before.offset.x,
              abs(zoomed.offset.y - before.offset.y) < 1 else {
            throw AudioPreferences.Error(message: "The MIDI editor did not zoom around the pinch point.")
        }
        let swipe = CGPoint(x: -60, y: -36)
        navigation.pan(.zero, .began)
        navigation.pan(swipe, .changed)
        navigation.pan(swipe, .ended)
        try await Task.sleep(for: .milliseconds(200))
        let scrollbar = try checkHorizontalScrollbar(in: window, editor: "MIDI Editor")
        guard let panned = read(), panned.offset.x > zoomed.offset.x, panned.offset.y > zoomed.offset.y,
              panned.zoom == zoomed.zoom else {
            throw AudioPreferences.Error(message: "The MIDI editor did not pan along both axes.")
        }
        let railPoint = scrollbar.convert(CGPoint(x: scrollbar.bounds.midX, y: scrollbar.bounds.midY), to: window)
        guard !input.acceptsTouch(at: railPoint), !input.acceptsTouch(at: railPoint, selecting: true) else {
            throw AudioPreferences.Error(message: "Piano-roll navigation intercepted a touch on its scrollbar.")
        }
        try await Self.capture("timeline-midi-editor-panned", settle: .zero)
        for (away, back, name) in [
            (MIDIViewportStage.close, MIDIViewportStage.reopen, "piano-viewport-reopened"),
            (.audio, .midi, "piano-viewport-returned")
        ] {
            show(away)
            try await Task.sleep(for: .milliseconds(200))
            guard touchSurface(.pianoRoll) == nil else {
                throw AudioPreferences.Error(message: "The piano roll stayed visible while leaving the editor.")
            }
            show(back)
            try await capture(name)
            let restored = touchSurface(.pianoRoll)?.navigation?.workflowViewport?()
            guard let restored, abs(restored.offset.x - panned.offset.x) < 1,
                  abs(restored.offset.y - panned.offset.y) < 1, restored.zoom == panned.zoom else {
                throw AudioPreferences.Error(message: "The piano roll did not restore its time and pitch position.")
            }
        }
    }

    @discardableResult
    private static func checkHorizontalScrollbar(in window: UIWindow, editor: String) throws -> UIView {
        func find(_ view: UIView) -> UIView? {
            if view.accessibilityIdentifier == "pinned-editor-horizontal-scrollbar",
               view.accessibilityLabel == "\(editor) horizontal scrollbar" { return view }
            return view.subviews.lazy.compactMap(find).first
        }
        guard let scrollbar = find(window), let thumb = scrollbar.subviews.first,
              thumb.bounds.width >= 18, thumb.bounds.width < scrollbar.bounds.width,
              thumb.bounds.height <= 6, thumb.frame.minX > 0 else {
            throw AudioPreferences.Error(message: "Use the proportional scrollbar in PinnedHorizontalRail for the iPad " + editor + ".")
        }
        let point = thumb.convert(CGPoint(x: thumb.bounds.midX, y: thumb.bounds.midY), to: window)
        guard PinnedHorizontalRail.ownsTouch(in: window.hitTest(point, with: nil)) else {
            throw AudioPreferences.Error(message: "The iPad " + editor + " scrollbar did not receive a touch on its thumb.")
        }
        return scrollbar
    }

    private static func checkTimelineNavigation(_ capture: (String) async throws -> Void) async throws {
        guard let input = touchSurface(.timeline), let window = input.window, let navigation = input.navigation,
              let read = navigation.workflowViewport, let before = read(), let bottom = navigation.bottom else {
            throw AudioPreferences.Error(message: "The Timeline touch viewport was unavailable.")
        }
        let start = CGPoint(x: navigation.leading + 1, y: navigation.top + 1)
        let end = CGPoint(x: input.bounds.maxX - 1, y: bottom - 1)
        let ruler = CGPoint(x: start.x, y: navigation.top / 2)
        guard input.acceptsTouch(at: input.convert(start, to: window), selecting: true),
              !input.acceptsTouch(at: input.convert(ruler, to: window)) else {
            throw AudioPreferences.Error(message: "The Timeline selection surface did not exclude the ruler.")
        }
        navigation.select(start, .began)
        navigation.select(end, .changed)
        try await capture("timeline-touch-selecting")
        navigation.select(end, .ended)
        guard let selected = read(), selected.selectionCount > 0,
              selected.offset == before.offset, selected.zoom == before.zoom else {
            throw AudioPreferences.Error(message: "The Timeline did not select clips without moving the viewport.")
        }
        let point = CGPoint(x: (start.x + end.x) / 2, y: (start.y + end.y) / 2)
        navigation.zoom(2, point)
        try await capture("timeline-touch-pinched")
        guard let zoomed = read(), zoomed.zoom > before.zoom, zoomed.offset.x > before.offset.x else {
            throw AudioPreferences.Error(message: "The Timeline did not zoom around the pinch point.")
        }
        let swipe = CGPoint(x: -60, y: 0)
        let swiped = CGPoint(x: end.x + swipe.x, y: end.y)
        input.trackPan(at: end, translation: .zero, phase: .began)
        input.trackPan(at: swiped, translation: swipe, phase: .changed)
        input.trackPan(at: swiped, translation: swipe, phase: .ended)
        try await capture("timeline-touch-panned")
        guard let panned = read(), panned.offset.x > zoomed.offset.x,
              panned.zoom == zoomed.zoom, panned.selectionCount == selected.selectionCount else {
            throw AudioPreferences.Error(message: "The Timeline pan changed the zoom or clip selection, or did not move.")
        }
    }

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

    static func capture(_ name: String) async throws {
        try await capture(name, settle: .seconds(1))
    }

    private static func capture(_ name: String, settle: Duration) async throws {
        let folder = URL.documentsDirectory
        try await Task.sleep(for: settle)
        try Data(name.utf8).write(to: folder.appending(path: "stage"), options: .atomic)
        for _ in 0..<300 {
            if FileManager.default.fileExists(atPath: folder.appending(path: name + ".done").path) { return }
            try await Task.sleep(for: .milliseconds(100))
        }
        throw CocoaError(.fileReadUnknown)
    }

    static func check(_ playback: SoundDeskPlayback, project: SoundDeskProject,
                      transport: (TransportCommand) -> Void, history: (Bool) -> Void,
                      gain: (Double) -> Void, switchPage: (String) -> Void,
                      saveProject: (URL, String) async throws -> Void,
                      showMIDIVelocityLane: () async throws -> Void,
                      pianoViewportStage: (MIDIViewportStage) -> Void,
                      editorViewportStage: (EditorViewportStage) async throws -> Void,
                      saveEditorViews: () async throws -> Void,
                      readEditorViewport: (String) -> (horizontal: Double, vertical: Double, zoom: Double)?,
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
            let options = ExportSettings().options(bounds: .init(startFrame: 0, endFrame: project.lastFrame),
                                                   projectRate: project.sampleRateHz)
            _ = try await playback.document(.init(operation: .export, path: file.path, overwrite: false, options: options))
            try await saveProject(folder, "Saved Demo")
            let entries = UserDefaults.standard.data(forKey: "recentProjects")
                .flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [[String: Any]]
            guard entries?.first?["name"] as? String == "Saved Demo",
                  let url = entries?.first?["url"] as? String,
                  URL(string: url)?.lastPathComponent == "Saved Demo" else {
                throw AudioPreferences.Error(message: "The newly saved project must appear first in Open recent.")
            }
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
            try await checkPianoRollNavigation(capture, show: pianoViewportStage)
            for kind in [CatalogKind.effects, .chords, .sources, .components] {
                try await catalogDrop(kind, capture)
            }
            try await clipRelease(capture)
            try await capture("timeline-touch-before")
            try await checkTimelineNavigation(capture)
            try await editorViewportStage(.prepareBeat)
            for (editor, other) in [("audio", "beat"), ("beat", "audio")] {
                try await editorViewportStage(.show(editor))
                try await Task.sleep(for: .milliseconds(350))
                guard let initial = readEditorViewport(editor) else { throw CocoaError(.fileReadUnknown) }
                try await editorViewportStage(.move(editor))
                if editor == "beat" {
                    try await Task.sleep(for: .milliseconds(200))
                    guard let window = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first
                    else { throw CocoaError(.fileReadUnknown) }
                    try checkHorizontalScrollbar(in: window, editor: "Beat Editor")
                    try await capture("beat-viewport-before", settle: .zero)
                } else {
                    try await capture(editor + "-viewport-before")
                }
                guard let before = readEditorViewport(editor),
                      before.horizontal > initial.horizontal, before.vertical > initial.vertical, before.zoom > initial.zoom else {
                    throw AudioPreferences.Error(message: "Could not pan and zoom the " + editor + " editor.")
                }
                for (away, stage) in [(EditorViewportStage.close, "reopened"), (.show(other), "returned")] {
                    try await editorViewportStage(away)
                    try await Task.sleep(for: .milliseconds(200))
                    guard readEditorViewport(editor) == nil else { throw CocoaError(.fileReadUnknown) }
                    try await editorViewportStage(.show(editor))
                    try await capture(editor + "-viewport-" + stage)
                    guard let restored = readEditorViewport(editor),
                          abs(restored.horizontal - before.horizontal) < 1,
                          abs(restored.vertical - before.vertical) < 1, restored.zoom == before.zoom else {
                        throw AudioPreferences.Error(message: "The " + editor + " editor did not restore its position and zoom.")
                    }
                }
            }
            try await saveEditorViews()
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
    let saveProject: (URL, String) async throws -> Void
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
