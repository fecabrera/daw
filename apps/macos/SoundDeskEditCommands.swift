#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

extension FocusedValues {
    @Entry var soundDeskFocusedEditTarget: EditTarget?
    @Entry var soundDeskTextEditing: Bool?
    @Entry var soundDeskUnitDeleteFocused: Bool?
}

enum SoundDeskKeyboardFocus: Hashable {
    case timeline, editor
}

enum WorkspaceLowerPane: String {
    case none, editor, effects

    var title: String { self == .effects ? "Effects Lane" : "Timeline Editor" }

    func focus(after previous: Self, inTimeline: Bool) -> SoundDeskKeyboardFocus? {
        guard inTimeline else { return nil }
        if self == .editor { return .editor }
        if self == .none && previous != .none { return .timeline }
        return nil
    }
}

enum EditAction: String, CaseIterable, Identifiable {
    case cut = "Cut"
    case copy = "Copy"
    case paste = "Paste"
    case pasteReplace = "Paste Replace"
    case selectAll = "Select All"

    static let clipboard: [Self] = [.cut, .copy, .paste, .pasteReplace]
    var id: Self { self }

    var shortcut: KeyboardShortcut {
        switch self {
        case .cut: KeyboardShortcut("x")
        case .copy: KeyboardShortcut("c")
        case .paste: KeyboardShortcut("v")
        case .pasteReplace: KeyboardShortcut("v", modifiers: [.command, .shift])
        case .selectAll: KeyboardShortcut("a")
        }
    }
}

struct EditTarget {
    let canPerform: (EditAction) -> Bool
    let perform: (EditAction) -> Void

#if os(macOS)
    @MainActor static func active(text: NSTextView?, focused: Self?, workspace: Self?) -> Self? {
        guard let text else { return focused ?? workspace }
        return Self(canPerform: { action in
            switch action {
            case .cut, .paste: text.isEditable
            case .copy, .selectAll: text.isSelectable
            case .pasteReplace: false
            }
        }, perform: { action in
            switch action {
            case .cut: text.cut(nil)
            case .copy: text.copy(nil)
            case .paste: text.paste(nil)
            case .selectAll: text.selectAll(nil)
            case .pasteReplace: break
            }
        })
    }
#else
    @MainActor static func active(text: UITextView?, focused: Self?, workspace: Self?) -> Self? {
        text == nil ? focused ?? workspace : nil
    }
#endif
}

struct EditorEditMenu: View {
    let items: EditorEditItems

    var body: some View {
        Menu("Edit") { items }
            .fixedSize()
            .tint(.primary)
    }
}

struct EditorEditItems: View {
    let target: EditTarget
    let canDelete: () -> Bool
    let delete: () -> Void

    var body: some View {
        ForEach(EditAction.clipboard) { action in
            editButton(action)
        }
        Button("Delete", action: delete)
            .disabled(!canDelete())
        Divider()
        editButton(.selectAll)
    }

    private func editButton(_ action: EditAction) -> some View {
        Button(action.rawValue) {
            SoundDeskPasteboard.shared.refresh()
            if target.canPerform(action) { target.perform(action) }
        }
        .disabled(!target.canPerform(action))
    }
}

struct MIDINoteClipboard: Codable {
    struct NoteSpan: Codable {
        var start: Double
        var end: Double
        let pitch: UInt8
        let velocity: UInt8
    }

    let project: UUID?
    let notes: [NoteSpan]

    func pastedNotes(in bounds: Range<Int>, tickAtOffset: (Double) -> Double) -> [SoundDeskProject.Asset.MIDI.Note]? {
        var pasted: [SoundDeskProject.Asset.MIDI.Note] = []
        for note in notes {
            let start = tickAtOffset(note.start).rounded()
            let sourceEnd = tickAtOffset(note.end).rounded()
            guard start.isFinite, sourceEnd.isFinite else { return nil }
            let end = max(start + 1, sourceEnd)
            guard start >= Double(bounds.lowerBound), end <= Double(bounds.upperBound), end > start,
                  (1...127).contains(note.velocity), note.pitch < 128 else { return nil }
            pasted.append(.init(id: UUID(), startTick: UInt32(start), lengthTicks: UInt32(end - start),
                                pitch: note.pitch, velocity: note.velocity))
        }
        return pasted
    }
}

@MainActor @Observable
final class SoundDeskPasteboard {
#if os(macOS)
    static let shared = SoundDeskPasteboard(.general)
    private static let noteType = NSPasteboard.PasteboardType("com.sounddesk.midi-notes")
    private let pasteboard: NSPasteboard
    private var changeCount = -1
    private(set) var clipToken: String?
    private(set) var midiNotes: MIDINoteClipboard?

    init(_ pasteboard: NSPasteboard) {
        self.pasteboard = pasteboard
        refresh()
    }

    func refresh() {
        let current = pasteboard.changeCount
        guard changeCount != current else { return }
        changeCount = current
        clipToken = pasteboard.string(forType: .string).flatMap { UUID(uuidString: $0) != nil ? $0 : nil }
        midiNotes = pasteboard.data(forType: Self.noteType).flatMap { try? JSONDecoder().decode(MIDINoteClipboard.self, from: $0) }
    }

    func writeClipToken(_ token: String) {
        pasteboard.clearContents()
        pasteboard.setString(token, forType: .string)
        refresh()
    }

    func writeNotes(_ notes: MIDINoteClipboard) -> Bool {
        guard let data = try? JSONEncoder().encode(notes) else { return false }
        pasteboard.clearContents()
        let written = pasteboard.setData(data, forType: Self.noteType)
        refresh()
        return written
    }

#else
    static let shared = SoundDeskPasteboard()
    private(set) var clipToken: String?
    private(set) var midiNotes: MIDINoteClipboard?
    func refresh() {}
    func writeClipToken(_ token: String) { clipToken = token; midiNotes = nil }
    func writeNotes(_ notes: MIDINoteClipboard) -> Bool {
        clipToken = nil
        midiNotes = notes
        return true
    }
#endif
}
