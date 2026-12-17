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
    static var location: CGPoint = .zero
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
        TouchMonitor.location = gesture.location(in: window)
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
    static func check(_ playback: SoundDeskPlayback, project: SoundDeskProject,
                      transport: (TransportCommand) -> Void, undo: () -> Void,
                      gain: (Double) -> Void, switchPage: (String) -> Void) async {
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
        do {
            try await capture("timeline")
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
            undo()
            for _ in 0..<100 {
                if playback.status.can_redo { break }
                try await Task.sleep(for: .milliseconds(50))
            }
            guard playback.status.can_redo else { throw CocoaError(.fileReadCorruptFile) }
            let snapshot = try await playback.loadDocument()
            guard snapshot.master.gainDb == project.master.gainDb else { throw CocoaError(.fileReadCorruptFile) }
            let file = folder.appending(path: "Demo.wav")
            let options = ExportOptions(sampleRateHz: project.sampleRateHz,
                                                bounds: .init(startFrame: 0, endFrame: project.lastFrame))
            _ = try await playback.document(.init(operation: .export, path: file.path, overwrite: false, options: options))
            _ = try await playback.saveAs(parent: folder, name: "Saved Demo")
            switchPage("instrument")
            try await capture("instrument")
            switchPage("timeline")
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

// Keep the controls in each group together. Only the first row shares space
// with the window controls. A narrow window gets additional rows as needed.
struct TouchToolbarLayout: Layout {
    let windowed: Bool
    private let gap: CGFloat = 10
    private var inset: CGFloat { windowed ? 64 : 0 }

    private func rows(_ subviews: Subviews, width: CGFloat) -> [[CGSize]] {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let total = sizes.reduce(inset - gap) { $0 + $1.width + gap }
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
                subviews[index].place(at: CGPoint(x: x, y: y + h / 2), anchor: .leading,
                                      proposal: ProposedViewSize(size))
                x += size.width + gap
                index += 1
            }
            y += h
        }
    }
}
