#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI
import UniformTypeIdentifiers

struct FinderDrop: DropDelegate {
    let hover: (URL?, CGPoint, Bool) -> Bool
    let prepare: (CGPoint, Bool, Int) -> (@MainActor @Sendable (URL?) -> Void)?
    let exit: () -> Void
    var singleFile = false

    nonisolated static func supports(_ url: URL) -> Bool {
        url.isFileURL && ["wav", "wave", "mp3", "aac", "m4a", "mp4", "opus", "ogg"].contains(url.pathExtension.lowercased())
    }

    func validateDrop(info: DropInfo) -> Bool {
        info.hasItemsConforming(to: [.fileURL])
    }

    func dropEntered(info: DropInfo) { _ = dropUpdated(info: info) }

    func dropUpdated(info: DropInfo) -> DropProposal? {
        let files = Self.files()
        let file = files?.first.flatMap { Self.supports($0) ? $0 : nil }
        if (singleFile && (files?.count ?? 0) > 1) || (files != nil && file == nil) {
            exit()
            return DropProposal(operation: .forbidden)
        }
        let allowed = hover(file, info.location, SoundDeskEvent.modifierFlags.contains(.shift))
        return DropProposal(operation: allowed ? .copy : .forbidden)
    }

    func dropExited(info: DropInfo) { exit() }

    func performDrop(info: DropInfo) -> Bool {
        let pasteboardFiles = Self.files()
        let file = pasteboardFiles?.first.flatMap { Self.supports($0) ? $0 : nil }
        let providers = info.itemProviders(for: [.fileURL])
        let count = max(providers.count, pasteboardFiles?.count ?? 0)
        guard file != nil || !providers.isEmpty, !singleFile || count <= 1,
              pasteboardFiles == nil || file != nil,
              let commit = prepare(info.location, SoundDeskEvent.modifierFlags.contains(.shift), count) else {
            exit()
            return false
        }
        defer { exit() }
        if let file {
            commit(file)
            return true
        }
        guard let provider = providers.first else { return false }
        _ = provider.loadObject(ofClass: NSURL.self) { value, _ in
            let url = value as? URL
            Task { @MainActor in commit(url.flatMap { Self.supports($0) ? $0 : nil }) }
        }
        return true
    }

    private static func files() -> [URL]? {
#if os(macOS)
        let urls = NSPasteboard(name: .drag).readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL]
        return urls.flatMap { $0.isEmpty ? nil : $0 }
#else
        nil
#endif
    }
}

struct SampleFileDrop: ViewModifier {
    let enabled: Bool
    let tint: Color
    let submit: @MainActor @Sendable (URL) -> Void
    @State private var targeted = false

    func body(content: Content) -> some View {
        content.overlay {
            if targeted {
                RoundedRectangle(cornerRadius: 5).strokeBorder(tint, lineWidth: 1.5).allowsHitTesting(false)
            }
        }
        .onDrop(of: [.fileURL], delegate: FinderDrop(hover: { _, _, _ in
            targeted = enabled
            return enabled
        }, prepare: { _, _, _ in
            guard enabled else { return nil }
            return { url in if let url { submit(url) } }
        }, exit: { targeted = false }, singleFile: true))
        .onChange(of: enabled) { _, value in if !value { targeted = false } }
    }
}
