#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct TimelineClipHoverPointer: ViewModifier {
    let style: (CGPoint) -> PointerStyle?
    @State private var location: CGPoint?

    func body(content: Content) -> some View {
        content
            .onContinuousHover { phase in
                switch phase {
                case .active(let point): location = point
                case .ended: location = nil
                }
            }
            .pointerStyle(location.flatMap(style))
    }
}

extension MIDINoteDragMode {
    @MainActor func cursor(dragging: Bool, option: Bool = false) -> SoundDeskCursor {
        guard self == .move else { return .resizeLeftRight }
        if !dragging { return .openHand }
        return copiesNotes(option: option) ? .dragCopy : .closedHand
    }
}

@MainActor
enum TimelineClipEdgePointer {
#if os(macOS)
    private static let leading = SoundDeskCursor.frameResize(position: .left, directions: .all)
    private static let trailing = SoundDeskCursor.frameResize(position: .right, directions: .all)
    private static let loop = symbol("repeat")
    private static let stretch = symbol("arrow.left.and.right")
    private static let boundary = SoundDeskCursor.resizeLeftRight
    private static let freeLeading = withoutSnap(leading)
    private static let freeTrailing = withoutSnap(trailing)
    private static let freeLoop = withoutSnap(loop)
    private static let freeStretch = withoutSnap(stretch)
    private static let freeBoundary = withoutSnap(boundary)

    static func cursor(for kind: TimelineClipPlacement.Edge.Kind, left: Bool,
                       option: Bool, shift: Bool) -> SoundDeskCursor {
        if kind == .fadeShape { return .crosshair }
        if kind == .fadeDuration { return boundary }
        switch option ? .stretch : kind {
        case .stretch: return shift ? freeStretch : stretch
        case .repeat: return shift ? freeLoop : loop
        case .boundary: return shift ? freeBoundary : boundary
        default:
            return left ? (shift ? freeLeading : leading) : (shift ? freeTrailing : trailing)
        }
    }

    static func style(_ cursor: SoundDeskCursor) -> PointerStyle {
        let size = cursor.image.size
        return .image(Image(nsImage: cursor.image),
                      hotSpot: UnitPoint(x: cursor.hotSpot.x / size.width, y: cursor.hotSpot.y / size.height))
    }

    private static func symbol(_ name: String) -> SoundDeskCursor {
        let size = NSSize(width: 24, height: 24)
        guard let outline = symbolImage(name, size: 15, color: .white),
              let glyph = symbolImage(name, size: 15, color: .black) else { return .resizeLeftRight }
        let image = NSImage(size: size, flipped: false) { rect in
            let bounds = rect.insetBy(dx: 3, dy: 4)
            for index in 0..<8 {
                let angle = Double(index) * .pi / 4
                outline.draw(in: bounds.offsetBy(dx: 1.2 * cos(angle), dy: 1.2 * sin(angle)))
            }
            glyph.draw(in: bounds)
            return true
        }
        return SoundDeskCursor(image: image, hotSpot: NSPoint(x: size.width / 2, y: size.height / 2))
    }

    private static func withoutSnap(_ cursor: SoundDeskCursor) -> SoundDeskCursor {
        guard let glyph = symbolImage("shift.fill", size: 7, color: .white) else { return cursor }
        let original = cursor.image
        let size = NSSize(width: original.size.width + 7, height: original.size.height + 5)
        let image = NSImage(size: size, flipped: false) { rect in
            original.draw(at: NSPoint(x: 0, y: 5), from: .zero, operation: .sourceOver, fraction: 1)
            let badge = NSRect(x: rect.maxX - 11, y: 0, width: 11, height: 11)
            NSColor.black.withAlphaComponent(0.86).setFill()
            NSBezierPath(ovalIn: badge).fill()
            glyph.draw(in: badge.insetBy(dx: 2, dy: 2))
            return true
        }
        return SoundDeskCursor(image: image, hotSpot: cursor.hotSpot)
    }

    private static func symbolImage(_ name: String, size: CGFloat, color: NSColor) -> NSImage? {
        NSImage(systemSymbolName: name, accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: size, weight: .semibold))?
            .withSymbolConfiguration(.init(paletteColors: [color]))
    }
#else
    static func cursor(for kind: TimelineClipPlacement.Edge.Kind, left: Bool, option: Bool, shift: Bool) -> SoundDeskCursor {
        .resizeLeftRight
    }
    static func style(_ cursor: SoundDeskCursor) -> PointerStyle { .default }
#endif
}

#if os(macOS)
typealias SoundDeskCursor = NSCursor
typealias SoundDeskEvent = NSEvent
@MainActor enum SoundDeskInput {
    static var event: NSEvent? { NSApp.currentEvent }
    static var editingText: Bool { NSApp.keyWindow?.firstResponder is NSTextView }
    static var modal: Bool { NSApp.modalWindow != nil }
    static var sheet: Bool { NSApp.keyWindow?.attachedSheet != nil }
}
#else
enum SoundDeskCursor {
    case crosshair, resizeUpDown, resizeLeftRight, arrow, dragCopy, openHand, closedHand, operationNotAllowed
    func set() {} // UIKit owns the pointer for indirect input.
}

struct SoundDeskEvent {
    typealias ModifierFlags = EventModifiers
    enum Kind { case leftMouseDown, leftMouseUp, keyDown }
    let type: Kind
    let timestamp: TimeInterval
    let clickCount: Int
    let modifierFlags: EventModifiers
    let isARepeat: Bool
    static let doubleClickInterval = 0.35
    static let pressedMouseButtons = 0
    @MainActor static var modifierFlags: EventModifiers { SoundDeskInput.shared.modifiers }
}

@MainActor @Observable final class SoundDeskInput {
    static let shared = SoundDeskInput()
    var modifiers: EventModifiers = []
    static var event: SoundDeskEvent?
    static var editingText = false
    static var modal: Bool { sheet }
    static var sheet: Bool {
        UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }
            .contains { $0.rootViewController?.presentedViewController != nil }
    }
}
#endif


/// Resolve a double-click on the second release while letting the first release act immediately.
struct PointerClickSequence<Target: Equatable> {
    private var lastClick: (target: Target, time: TimeInterval)?

    @MainActor
    mutating func isDoubleClick(on target: Target, event: SoundDeskEvent?) -> Bool {
        guard let event, event.type == .leftMouseUp else { return false }
        let previous = lastClick
        lastClick = (target, event.timestamp)
        guard event.clickCount == 2, let previous, previous.target == target else { return false }
        let interval = event.timestamp - previous.time
        return interval > 0 && interval <= SoundDeskEvent.doubleClickInterval
    }
}
