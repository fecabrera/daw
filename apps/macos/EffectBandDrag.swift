#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

extension Animation {
    static let stripSnap = Animation.easeOut(duration: 0.16)
}

struct StripDragControlBounds: PreferenceKey {
    static let defaultValue: [Anchor<CGRect>] = []

    static func reduce(value: inout [Anchor<CGRect>], nextValue: () -> [Anchor<CGRect>]) {
        value.append(contentsOf: nextValue())
    }
}

extension View {
    func stripDragControl(_ enabled: Bool = true) -> some View {
        anchorPreference(key: StripDragControlBounds.self, value: .bounds) { enabled ? [$0] : [] }
    }
}

struct EffectStripDragLayout: Equatable {
    let widths: [CGFloat]
    let starts: [CGFloat]
    let gap: CGFloat

    init(widths: [CGFloat], gap: CGFloat) {
        self.widths = widths
        self.gap = gap
        var start: CGFloat = 0
        starts = widths.map { width in
            defer { start += width + gap }
            return start
        }
    }

    func strip(at point: CGPoint, handle: CGRect? = nil) -> Int? {
        guard let index = starts.indices.first(where: {
            point.x >= starts[$0] && point.x < starts[$0] + widths[$0]
        }) else { return nil }
        let local = CGPoint(x: point.x - starts[index], y: point.y)
        return handle?.contains(local) == false ? nil : index
    }

    func insertionIndex(at leadingEdge: CGFloat) -> Int {
        let edge = leadingEdge - gap / 2
        return widths.indices.first { edge < center(of: $0) } ?? widths.count
    }

    func insertionOffset(at index: Int) -> CGFloat {
        let starts = starts
        if starts.indices.contains(index) { return starts[index] }
        return (starts.last ?? 0) + (widths.last ?? 0)
    }

    func target(source: Int, translation: CGFloat) -> Int {
        if translation < 0 {
            let leading = starts[source] + translation - gap / 2
            return starts.indices.prefix(source).first { leading <= center(of: $0) } ?? source
        }
        let trailing = starts[source] + widths[source] + translation + gap / 2
        return starts.indices.dropFirst(source + 1).last { trailing >= center(of: $0) } ?? source
    }

    func snappedOffset(from source: Int, to target: Int) -> CGFloat {
        let targetStart = source < target ? starts[target] + widths[target] - widths[source] : starts[target]
        return targetStart - starts[source]
    }

    func insertingCopy(atGrabbedSlot source: Int) -> Self {
        var widths = widths
        // The ghost owns the grabbed slot so the pointer keeps its grip.
        widths.insert(widths[source], at: source)
        return Self(widths: widths, gap: gap)
    }

    private func center(of index: Int) -> CGFloat { starts[index] + widths[index] / 2 }
}

struct EffectStripDragPreview {
    let source: Int
    var target: Int?
    var translation: CGFloat
    var held = true
    var scope: EffectStripDragScope?
    var trackDrop: MixerTrackDrop?
    var copying = false

    func offset(for index: Int, layout: EffectStripDragLayout) -> CGFloat {
        if index == source { return translation }
        guard let target else { return 0 }
        let pitch = layout.widths[source] + layout.gap
        if source < index && index <= target { return -pitch }
        if target <= index && index < source { return pitch }
        return 0
    }
}

struct EffectStripDragRedirect {
    struct Pointer {
        let id: UUID
        let ids: [UUID]
        let position: CGPoint
        let gripX: CGFloat
        let copying: Bool
        let released: Bool
    }

    // Return true when the lane should leave its local reorder slots alone.
    let route: (Pointer) -> Bool
    let cancel: () -> Void
}

struct EffectStripDragScope {
    let mixerOrder: MixerTrackOrder?
    let movingRows: [Int]
    let remainingRows: [Int]
    let source: Int
    let layout: EffectStripDragLayout
    private let firstRow: Int
    private let origin: CGFloat
    private let original: EffectStripDragLayout
    private let moving: EffectStripDragLayout
    private let remaining: EffectStripDragLayout
    private let remainingPositions: [Int: Int]
    private let movingPositions: [Int: Int]

    init(order: MixerTrackOrder, stripWidth: CGFloat) {
        self.init(firstRow: order.firstRow, source: order.source, movingRows: order.movingRows,
                  remainingRows: order.remainingRows, stripWidth: stripWidth, gap: 0, mixerOrder: order)
    }

    init(pressed: Int, ids: [UUID], selection: Set<UUID>, stripWidth: CGFloat, gap: CGFloat) {
        self.init(pressed: pressed, ids: ids, selection: selection,
                  layout: .init(widths: Array(repeating: stripWidth, count: ids.count), gap: gap))
    }

    init(pressed: Int, ids: [UUID], selection: Set<UUID>, layout: EffectStripDragLayout) {
        let selected = selection.contains(ids[pressed]) ? selection : [ids[pressed]]
        let moving = ids.indices.filter { selected.contains(ids[$0]) }
        let remaining = ids.indices.filter { !selected.contains(ids[$0]) }
        let source = remaining.firstIndex { $0 > pressed } ?? remaining.count
        self.init(firstRow: 0, origin: 0, source: source, movingRows: moving, remainingRows: remaining,
                  original: layout, mixerOrder: nil)
    }

    private init(firstRow: Int, source: Int, movingRows: [Int], remainingRows: [Int],
                 stripWidth: CGFloat, gap: CGFloat, mixerOrder: MixerTrackOrder?) {
        let original = EffectStripDragLayout(
            widths: Array(repeating: stripWidth, count: movingRows.count + remainingRows.count), gap: gap)
        self.init(firstRow: firstRow, origin: CGFloat(firstRow) * (stripWidth + gap), source: source,
                  movingRows: movingRows, remainingRows: remainingRows, original: original, mixerOrder: mixerOrder)
    }

    private init(firstRow: Int, origin: CGFloat, source: Int, movingRows: [Int], remainingRows: [Int],
                 original: EffectStripDragLayout, mixerOrder: MixerTrackOrder?) {
        self.firstRow = firstRow
        self.origin = origin
        self.source = source
        self.movingRows = movingRows
        self.remainingRows = remainingRows
        self.mixerOrder = mixerOrder
        self.original = original
        remainingPositions = Dictionary(uniqueKeysWithValues: remainingRows.enumerated().map { ($0.element, $0.offset) })
        movingPositions = Dictionary(uniqueKeysWithValues: movingRows.enumerated().map { ($0.element, $0.offset) })
        moving = .init(widths: movingRows.map { original.widths[$0 - firstRow] }, gap: original.gap)
        remaining = .init(widths: remainingRows.map { original.widths[$0 - firstRow] }, gap: original.gap)
        var widths = remaining.widths
        widths.insert(moving.insertionOffset(at: movingRows.count), at: source)
        layout = .init(widths: widths, gap: original.gap)
    }

    var movingOrigin: CGFloat { origin + layout.starts[source] }

    func changesOrder(at target: Int) -> Bool {
        let start = firstRow + target
        return movingRows.first != start || movingRows.last != start + movingRows.count - 1
    }

    func offset(forMovingRow row: Int, translation: CGFloat) -> CGFloat? {
        offsetInMovingGroup(of: row).map { movingOrigin + $0 + translation - origin - original.starts[row - firstRow] }
    }

    func offsetInMovingGroup(of row: Int) -> CGFloat? {
        movingPositions[row].map { moving.starts[$0] }
    }

    func offset(forStationaryRow row: Int, target: Int?) -> CGFloat {
        guard let target, let position = remainingPositions[row] else { return 0 }
        let inserted = position >= target ? layout.widths[source] + layout.gap : 0
        return remaining.starts[position] + inserted - original.starts[row - firstRow]
    }

    func snappedPreview(at target: Int, stripWidth: CGFloat, gap: CGFloat) -> EffectStripDragPreview {
        let scope = EffectStripDragScope(firstRow: firstRow, source: source, movingRows: movingRows,
                                                remainingRows: remainingRows, stripWidth: stripWidth, gap: gap,
                                                mixerOrder: mixerOrder)
        let translation = scope.layout.snappedOffset(from: source, to: target)
        return .init(source: source, target: target, translation: translation, held: false, scope: scope)
    }
}

extension View {
    func effectStripMonitor(enabled: Bool, strips: [UUID], layout: EffectStripDragLayout,
                                    axis: Axis = .horizontal,
                                    handle: CGRect? = nil,
                                    scopeAtPress: ((Int, CGPoint) -> EffectStripDragScope?)? = nil,
                                    resolveDrop: ((CGPoint, EffectStripDragPreview) -> EffectStripDragPreview)? = nil,
                                    catalogDragActive: Bool = false,
                                    allowsCopy: Bool = false,
                                    allowsCrossAxisDrag: Bool = false,
                                    redirect: EffectStripDragRedirect? = nil,
                                    click: ((UUID, SoundDeskEvent.ModifierFlags, Int) -> Void)? = nil,
                                    preview: @escaping (EffectStripDragPreview?) -> Void,
                                    commit: @escaping (UUID, Int, EffectStripDragPreview) -> Void) -> some View {
        backgroundPreferenceValue(StripDragControlBounds.self) { controls in
            GeometryReader { geometry in
                EffectStripDragInput(enabled: enabled, strips: strips, layout: layout, axis: axis,
                                             handle: handle, scopeAtPress: scopeAtPress, resolveDrop: resolveDrop,
                                             controls: controls.map { geometry[$0] }, catalogDragActive: catalogDragActive,
                                             allowsCopy: allowsCopy, allowsCrossAxisDrag: allowsCrossAxisDrag,
                                             redirect: redirect,
                                             globalOrigin: redirect == nil ? .zero : geometry.frame(in: .global).origin,
                                             click: click,
                                             preview: preview, commit: commit)
                    .accessibilityHidden(true)
            }
        }
    }

    func effectStripOffset(_ drag: EffectStripDragPreview?, index: Int,
                                   layout: EffectStripDragLayout, axis: Axis = .horizontal, animate: Bool,
                                   baseOffset: CGFloat = 0) -> some View {
        let moving = drag?.source == index
        let offset = baseOffset + (drag?.offset(for: index, layout: layout) ?? 0)
        return stripOffset(offset, axis: axis, moving: moving,
                                   animate: animate && !(moving && drag?.held == true))
    }

    func groupStripOffset(_ drag: EffectStripDragPreview?, index: Int,
                                  axis: Axis = .horizontal, animate: Bool) -> some View {
        let moving = drag.flatMap { $0.scope?.offset(forMovingRow: index, translation: $0.translation) }
        let offset = moving ?? drag?.scope?.offset(forStationaryRow: index, target: drag?.target) ?? 0
        return stripOffset(offset, axis: axis, moving: moving != nil,
                                   animate: animate && !(moving != nil && drag?.held == true))
    }

    func stripOffset(_ offset: CGFloat, axis: Axis = .horizontal, moving: Bool = false, animate: Bool) -> some View {
        shadow(color: .black.opacity(moving ? 0.24 : 0), radius: 5)
            .offset(x: axis == .horizontal ? offset : 0, y: axis == .vertical ? offset : 0)
            .animation(animate ? .stripSnap : nil, value: offset)
            .zIndex(moving ? 1 : 0)
    }
}

/// Observe the strip's drag areas before the enclosing scroll view handles the mouse.
#if os(macOS)
struct EffectStripDragInput: NSViewRepresentable {
    let enabled: Bool
    let strips: [UUID]
    let layout: EffectStripDragLayout
    let axis: Axis
    let handle: CGRect?
    let scopeAtPress: ((Int, CGPoint) -> EffectStripDragScope?)?
    let resolveDrop: ((CGPoint, EffectStripDragPreview) -> EffectStripDragPreview)?
    let controls: [CGRect]
    let catalogDragActive: Bool
    let allowsCopy: Bool
    let allowsCrossAxisDrag: Bool
    let redirect: EffectStripDragRedirect?
    let globalOrigin: CGPoint
    let click: ((UUID, SoundDeskEvent.ModifierFlags, Int) -> Void)?
    let preview: (EffectStripDragPreview?) -> Void
    let commit: (UUID, Int, EffectStripDragPreview) -> Void

    func makeNSView(context: Context) -> Monitor { Monitor() }

    func updateNSView(_ view: Monitor, context: Context) {
        view.preview = preview
        view.commit = commit
        view.controls = controls
        view.scopeAtPress = scopeAtPress
        view.resolveDrop = resolveDrop
        view.click = click
        if view.strips != strips || view.layout != layout || view.axis != axis || view.dragHandle != handle || (view.enabled && !enabled) {
            if view.dragging, let cancel = view.redirect?.cancel {
                Task { @MainActor in cancel() }
            }
            view.cancel(notify: false)
        }
        view.enabled = enabled
        view.strips = strips
        view.layout = layout
        view.axis = axis
        view.dragHandle = handle
        view.catalogDragActive = catalogDragActive
        view.allowsCopy = allowsCopy
        view.allowsCrossAxisDrag = allowsCrossAxisDrag
        view.redirect = redirect
        view.globalOrigin = globalOrigin
    }

    static func dismantleNSView(_ view: Monitor, coordinator: ()) {
        view.stop()
    }

    final class Monitor: NSView {
        var enabled = false
        var strips: [UUID] = []
        var layout = EffectStripDragLayout(widths: [], gap: 0)
        var axis: Axis = .horizontal
        var dragHandle: CGRect?
        var scopeAtPress: ((Int, CGPoint) -> EffectStripDragScope?)?
        var resolveDrop: ((CGPoint, EffectStripDragPreview) -> EffectStripDragPreview)?
        var controls: [CGRect] = []
        var allowsCopy = false
        var allowsCrossAxisDrag = false
        var redirect: EffectStripDragRedirect?
        var globalOrigin = CGPoint.zero
        var catalogDragActive = false {
            didSet { if catalogDragActive != oldValue { updateEdgeScrollTimer() } }
        }
        var click: ((UUID, SoundDeskEvent.ModifierFlags, Int) -> Void)?
        var preview: ((EffectStripDragPreview?) -> Void)?
        var commit: ((UUID, Int, EffectStripDragPreview) -> Void)?

        private struct Snap: Equatable {
            let index: Int
            var track: MixerTrackDrop?
        }

        private struct Press {
            let index: Int
            let point: CGPoint
            let windowPoint: CGPoint
            let scope: EffectStripDragScope?
            let modifiers: SoundDeskEvent.ModifierFlags
            let clickCount: Int
            let group: [UUID]
            let gripX: CGFloat
        }

        private var events: Any?
        private var lostFocus: NSObjectProtocol?
        private var press: Press?
        private var snap = TimelineSnapFeedback<Snap>()
        private(set) var dragging = false
        private var scrollTimer: Timer?
        private var dragWindowPoint: CGPoint?
        private var dragCopying = false
        private var showingCopyCursor = false
        private var isRedirecting = false

        override var isFlipped: Bool { true }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stop()
            guard let window else { return }
            lostFocus = NotificationCenter.default.addObserver(
                forName: NSWindow.didResignKeyNotification, object: window, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated { self?.cancel() }
            }
            events = SoundDeskEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseDragged, .leftMouseUp, .keyDown, .flagsChanged]) { [weak self] event in
                guard let self, let window = self.window, event.window === window else { return event }
                return self.handle(event)
            }
            updateEdgeScrollTimer()
        }

        func stop() {
            if let events { SoundDeskEvent.removeMonitor(events) }
            if let lostFocus { NotificationCenter.default.removeObserver(lostFocus) }
            events = nil
            lostFocus = nil
            cancel()
            scrollTimer?.invalidate()
            scrollTimer = nil
        }

        func cancel(notify: Bool = true) {
            snap.reset()
            press = nil
            dragWindowPoint = nil
            showCopyCursor(false)
            if notify && dragging { redirect?.cancel() }
            isRedirecting = false
            if dragging {
                dragging = false
                if notify { preview?(nil) }
            }
            updateEdgeScrollTimer()
        }

        private var canDrag: Bool { enabled && (strips.count > 1 || allowsCopy || redirect != nil) }

#if WORKFLOW_EVIDENCE
        func receiveWorkflowEvent(_ event: SoundDeskEvent) {
            _ = handle(event)
        }
#endif

        private func alongAxis(_ point: CGPoint) -> CGPoint {
            axis == .horizontal ? point : CGPoint(x: point.y, y: point.x)
        }

        private func handle(_ event: SoundDeskEvent) -> SoundDeskEvent? {
            let point = convert(event.locationInWindow, from: nil)
            switch event.type {
            case .leftMouseDown:
                cancel()
                guard canDrag || click != nil, !event.modifierFlags.contains(.control),
                      visibleRect.contains(point), let index = layout.strip(at: alongAxis(point), handle: dragHandle),
                      !controls.contains(where: { $0.contains(point) }) else { return event }
                if let content = window?.contentView,
                   content.hitTest(content.convert(event.locationInWindow, from: nil)) is NSScroller { return event }
                let scope = canDrag ? scopeAtPress?(index, point) : nil
                if canDrag && scopeAtPress != nil && scope == nil { return event }
                let group = redirect == nil ? [] : scope?.movingRows.map { strips[$0] } ?? [strips[index]]
                let gripX = (scope?.offsetInMovingGroup(of: index) ?? 0) + point.x - layout.starts[index]
                press = Press(index: index, point: point, windowPoint: event.locationInWindow,
                              scope: scope, modifiers: event.modifierFlags, clickCount: event.clickCount,
                              group: group, gripX: gripX)
                snap.reset(to: .init(index: scope?.source ?? index))
                // A monitored button must not receive a press whose release the drag will consume.
                if click != nil { return nil }
            case .leftMouseDragged:
                guard canDrag, let press else { return event }
                if !dragging {
                    guard movedFarEnough(from: press, to: event.locationInWindow) else { return event }
                    dragging = true
                    updateEdgeScrollTimer()
                }
                dragWindowPoint = event.locationInWindow
                dragCopying = event.modifierFlags.contains(.option)
                updatePreview(at: point)
                return nil
            case .flagsChanged:
                if (allowsCopy || redirect != nil), dragging, let dragWindowPoint {
                    let copying = event.modifierFlags.contains(.option)
                    if copying != dragCopying {
                        dragCopying = copying
                        updatePreview(at: convert(dragWindowPoint, from: nil))
                    }
                }
            case .leftMouseUp:
                if !dragging, canDrag, (allowsCopy || redirect != nil), let press,
                   movedFarEnough(from: press, to: event.locationInWindow) {
                    dragging = true
                }
                guard dragging else {
                    let pressed = press
                    cancel()
                    if let pressed, let click, visibleRect.contains(point),
                       layout.strip(at: alongAxis(point), handle: dragHandle) == pressed.index,
                       abs(event.locationInWindow.x - pressed.windowPoint.x) < 4,
                       abs(event.locationInWindow.y - pressed.windowPoint.y) < 4 {
                        click(strips[pressed.index], pressed.modifiers, pressed.clickCount)
                    }
                    return pressed != nil && click != nil ? nil : event
                }
                dragCopying = event.modifierFlags.contains(.option)
                if redirectDrag(at: point, released: true) {
                    cancel(notify: false)
                    preview?(nil)
                    return nil
                }
                let copying = allowsCopy && event.modifierFlags.contains(.option)
                guard let press, var drop = dragPreview(at: point), let target = drop.target,
                      copying || (drop.scope?.changesOrder(at: target) ?? (drop.source != target)) || drop.trackDrop != nil else {
                    cancel()
                    return nil
                }
                snap.update(.init(index: target, track: drop.trackDrop))
                cancel(notify: false)
                if !copying {
                    let activeLayout = drop.scope?.layout ?? layout
                    drop.translation = activeLayout.snappedOffset(from: drop.source, to: target)
                }
                drop.held = false
                preview?(drop)
                commit?(strips[press.index], press.index, drop)
                return nil
            case .keyDown where event.keyCode == 53 && press != nil:
                cancel()
                return nil
            default:
                break
            }
            return event
        }

        private func dragPreview(at point: CGPoint) -> EffectStripDragPreview? {
            guard let press else { return nil }
            let translation = alongAxis(point).x - alongAxis(press.point).x
            let source = press.scope?.source ?? press.index
            let activeLayout = press.scope?.layout ?? layout
            let visible = visibleRect
            let order = press.scope?.mixerOrder
            let aboveMixer = order != nil && order?.selection.first?.subtrack == nil && point.y < bounds.minY
                && (visible.minX..<visible.maxX).contains(point.x)
            let target = visible.contains(point) || aboveMixer
                ? activeLayout.target(source: source, translation: translation) : nil
            let preview = EffectStripDragPreview(source: source, target: target,
                                               translation: translation, scope: press.scope,
                                               copying: allowsCopy && dragCopying)
            return resolveDrop?(point, preview) ?? preview
        }

        private func updatePreview(at point: CGPoint) {
            let wasRedirecting = isRedirecting
            isRedirecting = redirectDrag(at: point, released: false)
            if isRedirecting {
                if !wasRedirecting {
                    snap.reset()
                    preview?(nil)
                }
                return
            }
            guard let drag = dragPreview(at: point) else { return }
            if redirect == nil { showCopyCursor(drag.copying && drag.target != nil) }
            if let target = drag.target { snap.update(.init(index: target, track: drag.trackDrop)) }
            preview?(drag)
        }

        private func showCopyCursor(_ showing: Bool) {
            guard showing != showingCopyCursor else { return }
            showingCopyCursor = showing
            (showing ? SoundDeskCursor.dragCopy : .arrow).set()
        }

        private func redirectDrag(at point: CGPoint, released: Bool) -> Bool {
            guard let redirect, let press else { return false }
            return redirect.route(.init(id: strips[press.index], ids: press.group,
                position: CGPoint(x: globalOrigin.x + point.x, y: globalOrigin.y + point.y),
                gripX: press.gripX, copying: dragCopying, released: released))
        }

        private func movedFarEnough(from press: Press, to windowPoint: CGPoint) -> Bool {
            let current = alongAxis(windowPoint)
            let initial = alongAxis(press.windowPoint)
            return abs(current.x - initial.x) >= 4 || (allowsCrossAxisDrag && abs(current.y - initial.y) >= 4)
        }

        private func updateEdgeScrollTimer() {
            guard window != nil, dragging || catalogDragActive else {
                scrollTimer?.invalidate()
                scrollTimer = nil
                return
            }
            guard scrollTimer == nil else { return }
            let timer = Timer(timeInterval: 1.0 / 60, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.scrollAtEdge() }
            }
            scrollTimer = timer
            RunLoop.main.add(timer, forMode: .common)
        }

        private func scrollAtEdge() {
            guard window?.isKeyWindow == true,
                  let dragWindowPoint = dragWindowPoint ?? (catalogDragActive ? window?.mouseLocationOutsideOfEventStream : nil),
                  let scrollView = enclosingScrollView, let document = scrollView.documentView else { return }
            let clip = scrollView.contentView
            let point = alongAxis(clip.convert(dragWindowPoint, from: nil)).x
            let start = alongAxis(clip.bounds.origin).x
            let length = axis == .horizontal ? clip.bounds.width : clip.bounds.height
            let contentLength = axis == .horizontal ? document.bounds.width : document.bounds.height
            let cross = alongAxis(convert(dragWindowPoint, from: nil)).y
            let crossOrigin = alongAxis(bounds.origin).y
            let crossLength = axis == .horizontal ? bounds.height : bounds.width
            guard cross >= crossOrigin, cross < crossOrigin + crossLength,
                  point >= start - 12, point <= start + length + 12 else { return }
            let leading = point - start
            let trailing = start + length - point
            let edge: CGFloat = 28
            let delta = leading < edge ? -min(edge, edge - leading) : trailing < edge ? min(edge, edge - trailing) : 0
            guard delta != 0 else { return }
            let next = min(max(0, contentLength - length), max(0, start + delta / 3))
            guard next != start else { return }
            var origin = clip.bounds.origin
            if axis == .horizontal { origin.x = next } else { origin.y = next }
            clip.scroll(to: origin)
            scrollView.reflectScrolledClipView(clip)
            if dragging { updatePreview(at: convert(dragWindowPoint, from: nil)) }
        }
    }
}
#else
struct EffectStripDragInput: View {
    let enabled: Bool
    let strips: [UUID]
    let layout: EffectStripDragLayout
    let axis: Axis
    let handle: CGRect?
    let scopeAtPress: ((Int, CGPoint) -> EffectStripDragScope?)?
    let resolveDrop: ((CGPoint, EffectStripDragPreview) -> EffectStripDragPreview)?
    let controls: [CGRect]
    let catalogDragActive: Bool
    let allowsCopy: Bool
    let allowsCrossAxisDrag: Bool
    let redirect: EffectStripDragRedirect?
    let globalOrigin: CGPoint
    let click: ((UUID, SoundDeskEvent.ModifierFlags, Int) -> Void)?
    let preview: (EffectStripDragPreview?) -> Void
    let commit: (UUID, Int, EffectStripDragPreview) -> Void
    var body: some View {
        TouchMonitor { start, point, finished in
            let local = axis == .horizontal ? start : CGPoint(x: start.y, y: start.x)
            guard enabled, !catalogDragActive, !controls.contains(where: { $0.contains(start) }),
                  let index = layout.strip(at: local, handle: handle), strips.indices.contains(index) else { return }
            let delta = axis == .horizontal ? point.x - start.x : point.y - start.y
            let scope = scopeAtPress?(index, start)
            var drag = EffectStripDragPreview(source: index, target: layout.target(source: index, translation: delta),
                                                      translation: delta, held: !finished, scope: scope)
            if let resolveDrop { drag = resolveDrop(point, drag) }
            if finished { commit(strips[index], index, drag); preview(nil) }
            else { preview(drag) }
        } cancel: { preview(nil) }
    }
}
#endif
