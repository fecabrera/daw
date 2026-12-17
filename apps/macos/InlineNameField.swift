#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

#if os(macOS)
struct InlineNameField: NSViewRepresentable {
    let label: String
    let name: String
    let fontSize: CGFloat
    var alignment: NSTextAlignment = .natural
    var commitOnBlur = false
    let commit: (String) -> Void
    let cancel: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(field: self) }

    func makeNSView(context: Context) -> NameField {
        let input = NameField()
        input.stringValue = name
        input.placeholderString = label
        input.setAccessibilityLabel(label)
        input.font = .systemFont(ofSize: fontSize, weight: .medium)
        input.alignment = alignment
        input.isBezeled = true
        input.bezelStyle = .roundedBezel
        input.usesSingleLineMode = true
        input.delegate = context.coordinator
        return input
    }

    func updateNSView(_ input: NameField, context: Context) {
        context.coordinator.field = self
    }

    static func dismantleNSView(_ input: NameField, coordinator: Coordinator) {
        input.delegate = nil
    }

    final class NameField: NSTextField {
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard window != nil else { return }
            DispatchQueue.main.async { [weak self] in
                guard let self, self.window != nil else { return }
                self.selectText(nil)
            }
        }
    }

    @MainActor
    final class Coordinator: NSObject, NSTextFieldDelegate {
        var field: InlineNameField
        private var finished = false

        init(field: InlineNameField) { self.field = field }

        func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
            if command == #selector(NSResponder.insertNewline(_:)) {
                finished = true
                field.commit(textView.string)
                return true
            }
            if command == #selector(NSResponder.cancelOperation(_:)) {
                finishWithoutCommit()
                return true
            }
            return false
        }

        nonisolated func controlTextDidEndEditing(_ notification: Notification) {
            let input = notification.object as? NSTextField
            MainActor.assumeIsolated {
                guard !finished else { return }
                if field.commitOnBlur, let input {
                    finished = true
                    field.commit(input.stringValue)
                } else {
                    finishWithoutCommit()
                }
            }
        }

        private func finishWithoutCommit() {
            guard !finished else { return }
            finished = true
            field.cancel()
        }
    }
}
#else
struct InlineNameField: View {
    let label: String
    let name: String
    let fontSize: CGFloat
    var alignment: NSTextAlignment = .natural
    var commitOnBlur = false
    let commit: (String) -> Void
    let cancel: () -> Void
    @State private var draft = ""
    @FocusState private var focused: Bool
    @State private var submitted = false
    var body: some View {
        TextField(label, text: $draft)
            .font(.system(size: fontSize)).focused($focused)
            .multilineTextAlignment(alignment == .center ? .center : .leading)
            .onAppear { draft = name; focused = true }
            .onSubmit { submitted = true; commit(draft) }
            .onChange(of: focused) { _, active in
                if !active && !submitted { commitOnBlur ? commit(draft) : cancel() }
            }
    }
}
#endif
