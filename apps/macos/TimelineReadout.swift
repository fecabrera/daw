import AppKit
import SwiftUI

struct TimelineReadout<Value: Equatable>: View {
    struct Editor {
        let text: (Value) -> String
        let parse: (String) -> Value?
        let invalidMessage: String
    }

    let label: String
    let value: Value
    var shiftHeld = false
    var dragEnabled = true
    var pointsPerStep = 1.0
    var commitsOnRelease = false
    var dragLimits: (Value) -> ClosedRange<Double>? = { _ in nil }
    var cancellation = 0
    var editor: Editor?
    let text: (Value) -> String
    let adjusted: (Value, Double) -> Value
    let update: (Value) -> Void
    var reportError: (String) -> Void = { _ in }
    var previewChanged: (Value?) -> Void = { _ in }
    var dragActivity: (Bool) -> Void = { _ in }

    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.appearsActive) private var appearsActive
    @GestureState private var pointerDown = false
    @FocusState private var editorFocused: Bool
    @State private var drag: Drag?
    @State private var dragCancelled = false
    @State private var editing = false
    @State private var draft = ""
    @State private var selection: TextSelection?

    private struct Drag {
        let original: Value
        var preview: Value
        var motion = TimelineReadoutMotion()
    }

    var body: some View {
        Text(text(drag?.preview ?? value))
            .padding(.vertical, 5)
            .contentShape(Rectangle())
            .pointerStyle(isEnabled && dragEnabled ? resizePointer : nil)
            .gesture(DragGesture(minimumDistance: 2)
                .updating($pointerDown) { _, active, _ in active = true }
                .onChanged { move(to: $0.translation.height) }
                .onEnded { _ in
                    if commitsOnRelease, let drag, drag.preview != drag.original {
                        update(drag.preview)
                    }
                    drag = nil
                    dragActivity(false)
                }, isEnabled: dragEnabled)
            .onTapGesture(count: 2) { startEditing() }
            .onChange(of: pointerDown) { _, down in
                if !down {
                    drag = nil
                    dragCancelled = false
                    dragActivity(false)
                }
            }
            .onChange(of: drag?.preview) { _, preview in
                if commitsOnRelease { previewChanged(preview) }
            }
            .onChange(of: cancellation) { cancel() }
            .onChange(of: appearsActive) { _, active in
                if !active && (drag != nil || editing) { cancel() }
            }
            .onChange(of: isEnabled) { _, enabled in
                if !enabled { cancel() }
            }
            .onChange(of: value) { _, revised in
                if editing || (commitsOnRelease && drag.map { $0.original != revised } == true) { cancel() }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
            .accessibilityValue(text(drag?.preview ?? value))
            .accessibilityAdjustableAction { direction in
                guard isEnabled, dragEnabled, !editing else { return }
                switch direction {
                case .increment: update(adjusted(value, 1))
                case .decrement: update(adjusted(value, -1))
                @unknown default: break
                }
            }
            .opacity(editing ? 0 : 1)
            .accessibilityHidden(editing)
            .overlay {
                if editing, let editor {
                    TextField(label, text: $draft, selection: $selection)
                        .textFieldStyle(.plain)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 1)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(Color(nsColor: .textBackgroundColor), in: .rect(cornerRadius: 3))
                        .focused($editorFocused)
                        .focusedValue(\.timelineTextEditing, true)
                        .onAppear { editorFocused = true }
                        .onChange(of: editorFocused) { _, focused in
                            if !focused && editing { cancel() }
                        }
                        .onSubmit { submit(editor) }
                        .onExitCommand { cancel() }
                }
            }
    }

    private var resizePointer: PointerStyle {
        let cursor = NSCursor.resizeUpDown
        let size = cursor.image.size
        return .image(Image(nsImage: cursor.image),
                      hotSpot: UnitPoint(x: cursor.hotSpot.x / size.width, y: cursor.hotSpot.y / size.height))
    }

    private func move(to y: Double) {
        guard isEnabled, appearsActive, !editing, !dragCancelled else { return }
        var next = drag ?? Drag(original: value, preview: value)
        guard next.motion.move(to: y, pointsPerStep: pointsPerStep, fine: shiftHeld,
                               limits: dragLimits(next.original)) else { return }
        if drag == nil { dragActivity(true) }
        let revised = adjusted(next.original, next.motion.units)
        let changed = revised != next.preview
        next.preview = revised
        drag = next
        if changed && !commitsOnRelease { update(revised) }
    }

    private func startEditing() {
        guard isEnabled, appearsActive, let editor else { return }
        draft = editor.text(value)
        selection = TextSelection(range: draft.startIndex..<draft.endIndex)
        editing = true
    }

    private func submit(_ editor: Editor) {
        guard editing else { return }
        let revised = editor.parse(draft.trimmingCharacters(in: .whitespacesAndNewlines))
        cancel()
        if let revised {
            if revised != value { update(revised) }
        } else {
            reportError(editor.invalidMessage)
        }
    }

    private func cancel() {
        if drag != nil { dragActivity(false) }
        dragCancelled = pointerDown
        drag = nil
        editing = false
        editorFocused = false
    }
}
