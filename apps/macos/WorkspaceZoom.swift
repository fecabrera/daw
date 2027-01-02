#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

/// The ruler, clip window and scroll position need the same transform on the
/// first layout, before the editor publishes its viewport to the workspace.
struct AudioEditorWindow {
    let span: Double
    let zoom: Double
    let scale: Double
    let offset: Double

    init(width: Double, rate: Double, length: Double, span: Double?, zoom: Double,
         offset: Double, previousScale: Double?, pending: ProjectEditorViewport?,
         fit: (start: UInt64, frames: UInt64)?, attaching: Bool) {
        self.span = span ?? length
        let base = width / self.span * rate
        if let fit {
            let frames = Double(max(1, fit.frames))
            self.zoom = log2(self.span / frames)
            scale = base * exp2(self.zoom)
            self.offset = Double(fit.start) * width / frames
        } else if let pending {
            self.zoom = log2(pending.zoom / base)
            scale = pending.zoom
            self.offset = pending.scroll * scale
        } else {
            self.zoom = zoom
            scale = base * exp2(zoom)
            if attaching, let previousScale {
                self.offset = offset / previousScale * scale
            } else {
                self.offset = offset
            }
        }
    }
}

/// Apply a saved Beat offset only after the scroll view can show it.
struct BeatVerticalRestore {
    enum Update: Equatable {
        case wait
        case scrollTo(CGFloat)
        case accept(CGFloat)
    }

    private enum State {
        case inactive
        case pending(CGFloat)
        case attached
    }

    private var state = State.inactive

    mutating func begin(at offset: CGFloat) { state = .pending(offset) }
    mutating func end() { state = .inactive }
    mutating func beginUserScroll() { state = .attached }

    mutating func update(offset: CGFloat, limit: CGFloat) -> Update {
        switch state {
        case .inactive:
            return .wait
        case .pending(let target):
            // Scroll geometry is rounded to the backing pixel when the layout settles.
            guard limit + 0.5 >= target else { return .wait }
            guard abs(offset - target) <= 0.5 else { return .scrollTo(min(target, limit)) }
            state = .attached
            return .accept(offset)
        case .attached:
            return .accept(offset)
        }
    }
}

struct PinnedHorizontalRail: View {
    static let height = OverlayScrollers.railHeight

#if os(iOS)
    static func ownsTouch(in view: UIView?) -> Bool {
        guard let view else { return false }
        return view is PinnedHorizontalScroller.Scroller || ownsTouch(in: view.superview)
    }
#endif

    let offset: CGFloat
    let viewport: CGFloat
    let contentWidth: CGFloat
    var externalHover: Bool? = nil
    var editorLabel = "Beat Editor"
    let scroll: (CGFloat) -> Void
    @State private var hovered = false
    @State private var tracking = false
    @State private var moved = 0
    @State private var recentlyScrolled = false

    var body: some View {
        let overflows = contentWidth > viewport + 0.5
        let visible = overflows && ((externalHover ?? hovered) || tracking || recentlyScrolled)
        Color.clear
            .frame(height: Self.height)
            .contentShape(Rectangle())
            .overlay {
                if overflows {
                    PinnedHorizontalScroller(offset: offset, viewport: viewport, contentWidth: contentWidth,
                                                     editorLabel: editorLabel, scroll: scroll, track: { tracking = $0 })
                        .opacity(visible ? 1 : 0)
                        .allowsHitTesting(visible)
                        .accessibilityHidden(!visible)
                }
            }
            .onHover { hovered = $0 }
            .onChange(of: offset) { _, _ in moved &+= 1 }
            .task(id: moved) {
                guard moved != 0 else { return }
                recentlyScrolled = true
                try? await Task.sleep(for: OverlayScrollers.hideDelay)
                if !Task.isCancelled { recentlyScrolled = false }
            }
            .animation(.easeOut(duration: 0.20), value: visible)
            .allowsHitTesting(externalHover == nil || visible)
    }
}

#if os(macOS)
private struct PinnedHorizontalScroller: NSViewRepresentable {
    let offset: CGFloat
    let viewport: CGFloat
    let contentWidth: CGFloat
    let editorLabel: String
    let scroll: (CGFloat) -> Void
    let track: (Bool) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeNSView(context: Context) -> Scroller {
        let scroller = Scroller(frame: CGRect(x: 0, y: 0, width: 100, height: PinnedHorizontalRail.height))
        scroller.controlSize = .small
        scroller.scrollerStyle = .legacy
        scroller.target = context.coordinator
        scroller.action = #selector(Coordinator.scroll(_:))
        scroller.setAccessibilityLabel("\(editorLabel) horizontal scrollbar")
        return scroller
    }

    func updateNSView(_ scroller: Scroller, context: Context) {
        context.coordinator.control = self
        scroller.track = track
        let proportion = contentWidth > 0 ? min(1, viewport / contentWidth) : 1
        let value = extent > 0 ? min(1, max(0, offset / extent)) : 0
        if scroller.knobProportion != proportion { scroller.knobProportion = proportion }
        if scroller.doubleValue != value { scroller.doubleValue = value }
        if !scroller.isEnabled { scroller.isEnabled = true }
    }

    private var extent: CGFloat { max(0, contentWidth - viewport) }

    final class Scroller: NSScroller {
        var track: ((Bool) -> Void)?

        override func mouseDown(with event: SoundDeskEvent) {
            track?(true)
            defer { track?(false) }
            super.mouseDown(with: event)
        }
    }

    @MainActor
    final class Coordinator: NSObject {
        var control: PinnedHorizontalScroller

        init(_ control: PinnedHorizontalScroller) { self.control = control }

        @objc func scroll(_ scroller: NSScroller) {
            let next: CGFloat
            switch scroller.hitPart {
            case .decrementLine: next = control.offset - 24
            case .incrementLine: next = control.offset + 24
            case .decrementPage: next = control.offset - control.viewport
            case .incrementPage: next = control.offset + control.viewport
            default: next = scroller.doubleValue * control.extent
            }
            control.scroll(min(control.extent, max(0, next)))
        }
    }
}

/// Timeline and editor scrollers overlay their content even when macOS
/// shows permanent scrollers for other views.
struct OverlayScrollers: NSViewRepresentable {
    static let railHeight: CGFloat = 16
    static let hideDelay: Duration = .seconds(1)

    var hoverEntireViewport = false
    var applyOverlayOnMount = false

    func makeNSView(context: Context) -> Attachment {
        let attachment = Attachment()
        attachment.applyOverlayOnMount = applyOverlayOnMount
        return attachment
    }
    func updateNSView(_ view: Attachment, context: Context) {
        view.hoverEntireViewport = hoverEntireViewport
        view.scheduleStyle()
    }
    static func dismantleNSView(_ view: Attachment, coordinator: ()) { view.detach() }

    final class Attachment: NSView {
        private enum Rail { case horizontal, vertical }

        var hoverEntireViewport = false
        var applyOverlayOnMount = false
        private weak var scrollView: NSScrollView?
        private var clipFrameObservation: NSObjectProtocol?
        private var preferredStyleObservation: NSObjectProtocol?
        private var tracking: NSTrackingArea?
        private var styleTask: Task<Void, Never>?
        private var hoverTask: Task<Void, Never>?
        private var restoreTask: Task<Void, Never>?
        private weak var dimmedScroller: NSScroller?
        private var previousAlpha: CGFloat = 1

#if WORKFLOW_EVIDENCE
        private var workflowPointer: CGPoint?
        private var workflowOwnsPointer = false
        private(set) var workflowVerticalFlashes = 0
        var workflowIsHovering: Bool { hoverTask != nil }

        func workflowMovePointer(with event: SoundDeskEvent) {
            workflowOwnsPointer = true
            workflowPointer = event.locationInWindow
            updateHover(event)
        }

        func workflowExitPointer() {
            workflowOwnsPointer = true
            workflowPointer = nil
            stopHover()
        }

        func workflowReleasePointer() {
            workflowExitPointer()
            workflowOwnsPointer = false
        }
#endif

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if window == nil {
                detach()
            } else if applyOverlayOnMount {
                // The Mixer banks must measure their fixed-height strips with overlay scrollers on the first layout.
                applyStyle()
            } else {
                scheduleStyle()
            }
        }

        override func viewDidMoveToSuperview() {
            super.viewDidMoveToSuperview()
            if superview == nil { detach() } else { scheduleStyle() }
        }

        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func layout() {
            super.layout()
            scheduleStyle()
        }

        func scheduleStyle() {
            guard window != nil, styleTask == nil else { return }
            if let scroll = enclosingScrollView, scrollView === scroll,
               scroll.scrollerStyle == .overlay, scroll.autohidesScrollers { return }
            // AppKit retiles the viewport when its scroller style changes.
            // Let SwiftUI finish the current layout pass before that happens.
            styleTask = Task { @MainActor [weak self] in
                try? await Task.sleep(for: .milliseconds(40))
                guard !Task.isCancelled, let self else { return }
                self.styleTask = nil
                self.applyStyle()
            }
        }

        func applyStyle() {
            guard window != nil, let scroll = enclosingScrollView else { return }
            let firstAttachment = scrollView !== scroll
            if firstAttachment { attach(to: scroll) }
            if scroll.scrollerStyle != .overlay { scroll.scrollerStyle = .overlay }
            // A legacy-only scroller can prevent AppKit from switching the viewport.
            if hoverEntireViewport, scroll.scrollerStyle != .overlay, let old = scroll.verticalScroller,
               type(of: old) != NSScroller.self {
                let scroller = NSScroller(frame: old.frame)
                scroller.controlSize = old.controlSize
                scroller.target = old.target
                scroller.action = old.action
                scroll.verticalScroller = scroller
                scroll.scrollerStyle = .overlay
            }
            if !scroll.autohidesScrollers { scroll.autohidesScrollers = true }
        }

        private func attach(to scroll: NSScrollView) {
            detach()
            let area = NSTrackingArea(rect: .zero,
                options: [.mouseEnteredAndExited, .mouseMoved, .activeInKeyWindow, .inVisibleRect],
                owner: self, userInfo: nil)
            scroll.addTrackingArea(area)
            scrollView = scroll
            tracking = area
            // A style change retiles the clip view without necessarily laying out this attachment.
            let center = NotificationCenter.default
            let clip = scroll.contentView
            clip.postsFrameChangedNotifications = true
            clipFrameObservation = center.addObserver(forName: NSView.frameDidChangeNotification,
                                                       object: clip, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.scheduleStyle() }
            }
            preferredStyleObservation = center.addObserver(forName: NSScroller.preferredScrollerStyleDidChangeNotification,
                                                            object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.scheduleStyle() }
            }
        }

        override func mouseEntered(with event: SoundDeskEvent) { mouseMoved(with: event) }

        override func mouseMoved(with event: SoundDeskEvent) {
#if WORKFLOW_EVIDENCE
            guard !workflowOwnsPointer else { return }
#endif
            updateHover(event)
        }

        override func mouseExited(with event: SoundDeskEvent) {
#if WORKFLOW_EVIDENCE
            guard !workflowOwnsPointer else { return }
#endif
            stopHover()
        }

        private func updateHover(_ event: SoundDeskEvent) {
            guard let scrollView, let hoveredRail = rail(at: event.locationInWindow, in: scrollView) else {
                stopHover()
                return
            }
            guard hoverTask == nil else { return }
            restoreTask?.cancel()
            restoreTask = nil
            dim(hoveredRail == .horizontal ? scrollView.verticalScroller : scrollView.horizontalScroller)
            flashScrollers(in: scrollView, rail: hoveredRail)
            // AppKit fades a flash even while the pointer is stationary over the rail.
            hoverTask = Task { [weak self] in
                while !Task.isCancelled {
                    guard let self, let scrollView = self.scrollView,
                          let window = scrollView.window, window.isKeyWindow,
                          let rail = self.rail(at: self.hoverLocation(in: window), in: scrollView) else {
                        self?.stopHover()
                        return
                    }
                    // Flashing a scroll view wakes both native scrollers. Mask the other
                    // scroller without changing its geometry or AppKit's fade animation.
                    self.dim(rail == .horizontal ? scrollView.verticalScroller : scrollView.horizontalScroller)
                    self.flashScrollers(in: scrollView, rail: rail)
                    try? await Task.sleep(for: .milliseconds(150))
                }
            }
        }

        private func hoverLocation(in window: NSWindow) -> CGPoint {
#if WORKFLOW_EVIDENCE
            if let workflowPointer { return workflowPointer }
#endif
            return window.mouseLocationOutsideOfEventStream
        }

        private func flashScrollers(in scrollView: NSScrollView, rail: Rail) {
#if WORKFLOW_EVIDENCE
            if rail == .vertical { workflowVerticalFlashes += 1 }
#endif
            scrollView.flashScrollers()
        }

        private func rail(at location: CGPoint, in scrollView: NSScrollView) -> Rail? {
            let point = scrollView.convert(location, from: nil)
            let bounds = scrollView.bounds
            let bottom = scrollView.isFlipped ? bounds.maxY - point.y : point.y - bounds.minY
            guard scrollView.visibleRect.contains(point) else { return nil }
            if isOverVerticalRail(location, in: scrollView) { return .vertical }
            guard scrollView.hasHorizontalScroller, bottom <= OverlayScrollers.railHeight,
                  let document = scrollView.documentView,
                  document.bounds.width > scrollView.documentVisibleRect.width + 0.5 else { return nil }
            // The vertical scroller owns the shared corner in nested scroll views.
            if let parent = scrollView.superview?.enclosingScrollView,
               isOverVerticalRail(location, in: parent) { return nil }
            return .horizontal
        }

        private func isOverVerticalRail(_ location: CGPoint, in scrollView: NSScrollView) -> Bool {
            guard scrollView.hasVerticalScroller, let document = scrollView.documentView,
                  document.bounds.height > scrollView.documentVisibleRect.height + 0.5 else { return false }
            let point = scrollView.convert(location, from: nil)
            return scrollView.visibleRect.contains(point)
                && (hoverEntireViewport || scrollView.bounds.maxX - point.x <= OverlayScrollers.railHeight)
        }

        private func dim(_ scroller: NSScroller?) {
            if dimmedScroller !== scroller {
                let oldScroller = dimmedScroller
                let oldAlpha = previousAlpha
                dimmedScroller = scroller
                previousAlpha = scroller?.alphaValue ?? 1
                scroller?.alphaValue = 0
                oldScroller?.alphaValue = oldAlpha
            } else {
                scroller?.alphaValue = 0
            }
        }

        private func stopHover() {
            guard hoverTask != nil else { return }
            hoverTask?.cancel()
            hoverTask = nil
            guard dimmedScroller != nil else { return }
            // Keep the other scroller masked until the last native flash has faded.
            restoreTask = Task { [weak self] in
                try? await Task.sleep(for: OverlayScrollers.hideDelay)
                guard !Task.isCancelled, let self else { return }
                self.dim(nil)
                self.restoreTask = nil
            }
        }

        func detach() {
            styleTask?.cancel()
            styleTask = nil
            if let tracking { scrollView?.removeTrackingArea(tracking) }
            tracking = nil
            let center = NotificationCenter.default
            if let clipFrameObservation { center.removeObserver(clipFrameObservation) }
            if let preferredStyleObservation { center.removeObserver(preferredStyleObservation) }
            clipFrameObservation = nil
            preferredStyleObservation = nil
            scrollView = nil
            stopHover()
            restoreTask?.cancel()
            restoreTask = nil
            dim(nil)
        }
    }
}

#else
private struct PinnedHorizontalScroller: UIViewRepresentable {
    let offset: CGFloat
    let viewport: CGFloat
    let contentWidth: CGFloat
    let editorLabel: String
    let scroll: (CGFloat) -> Void
    let track: (Bool) -> Void

    func makeUIView(context: Context) -> Scroller {
        Scroller(control: self)
    }

    func updateUIView(_ scroller: Scroller, context: Context) {
        scroller.control = self
        scroller.setNeedsLayout()
    }

    final class Scroller: UIView {
        var control: PinnedHorizontalScroller
        private let thumb = UIView()
        private var dragAnchor: CGFloat?
        private var extent: CGFloat { max(0, control.contentWidth - control.viewport) }
        private var fraction: CGFloat { extent > 0 ? min(1, max(0, control.offset / extent)) : 0 }

        init(control: PinnedHorizontalScroller) {
            self.control = control
            super.init(frame: .zero)
            thumb.backgroundColor = .label.withAlphaComponent(0.45)
            thumb.layer.cornerRadius = 2
            thumb.isUserInteractionEnabled = false
            addSubview(thumb)
            isAccessibilityElement = true
            accessibilityTraits = .adjustable
            accessibilityIdentifier = "pinned-editor-horizontal-scrollbar"
            accessibilityLabel = "\(control.editorLabel) horizontal scrollbar"
        }

        required init?(coder: NSCoder) { nil }

        override func layoutSubviews() {
            super.layoutSubviews()
            let width = bounds.width
            let proportion = control.contentWidth > 0 ? min(1, control.viewport / control.contentWidth) : 1
            let thumbWidth = min(width, max(18, width * proportion))
            thumb.frame = CGRect(x: (width - thumbWidth) * fraction, y: bounds.maxY - 7, width: thumbWidth, height: 4)
            accessibilityValue = Double(fraction).formatted(.percent.precision(.fractionLength(0)))
        }

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
            guard let x = touches.first?.location(in: self).x else { return }
            control.track(true)
            if x >= thumb.frame.minX && x <= thumb.frame.maxX {
                dragAnchor = x - thumb.frame.minX
            } else {
                page(by: x < thumb.frame.minX ? -1 : 1)
            }
        }

        override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
            let travel = bounds.width - thumb.bounds.width
            guard let x = touches.first?.location(in: self).x, let dragAnchor, travel > 0 else { return }
            control.scroll(min(1, max(0, (x - dragAnchor) / travel)) * extent)
        }

        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { endTracking() }
        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { endTracking() }
        override func accessibilityIncrement() { page(by: 1) }
        override func accessibilityDecrement() { page(by: -1) }

        private func endTracking() {
            dragAnchor = nil
            control.track(false)
        }

        private func page(by direction: CGFloat) {
            control.scroll(min(extent, max(0, control.offset + direction * control.viewport)))
        }
    }
}
struct OverlayScrollers: View {
    static let railHeight: CGFloat = 16
    static let hideDelay: Duration = .seconds(1)
    var hoverEntireViewport = false
    var applyOverlayOnMount = false
    var body: some View { EmptyView() }
}
#endif
enum WorkspaceZoom {
    static let trackHeightRange = 0.0...4.0
    static let trackHeightStep = 0.01
    static let minimumTrackRowHeight: CGFloat = 22

    static func trackRowHeight(at size: Double) -> CGFloat {
        size < 1 ? minimumTrackRowHeight + 20 * size : 28 * size + 14
    }

    static func zoomTrackHeight(_ size: Double, by factor: Double) -> Double {
        let height = (trackRowHeight(at: size) - 14) * factor + 14
        let proposed = height < 42 ? (height - minimumTrackRowHeight) / 20 : (height - 14) / 28
        return min(trackHeightRange.upperBound, max(trackHeightRange.lowerBound, Double(proposed)))
    }

    static func trackHeightAtPointer(_ value: Double) -> Double {
        let hundredths = (value * 100).rounded()
        let whole = (hundredths / 100).rounded()
        // Compare hundredths so both sides of the 0.15 snap zone are inclusive.
        return abs(hundredths - whole * 100) <= 15 ? whole : hundredths / 100
    }

    enum Action: Equatable {
        case panTime(Double)
        case panTracks(Double)
        case time(Double)
        case tracks(Double)
    }

    enum TouchPhase: Equatable { case began, changed, ended, cancelled }

    static func panOrigin(_ origin: CGPoint, by translation: CGPoint, limit: CGPoint) -> CGPoint {
        CGPoint(x: min(max(0, limit.x), max(0, origin.x - translation.x)),
                y: min(max(0, limit.y), max(0, origin.y - translation.y)))
    }

    static func wheelAction(dx: Double, dy: Double, precise: Bool, shift: Bool, command: Bool,
                            overPinnedLanes: Bool = false) -> Action? {
        guard dx.isFinite, dy.isFinite else { return nil }
        if !shift && !command {
            if overPinnedLanes {
                let unit = precise ? 1.0 : 36.0
                if abs(dx) > abs(dy) { return .panTime(-dx * unit) }
                return dy == 0 ? nil : .panTracks(-dy * unit)
            }
            // Leave trackpad swipes and horizontal wheels to the native scrollers.
            return !precise && dy != 0 && abs(dy) >= abs(dx) ? .panTracks(-dy * 36) : nil
        }
        // AppKit may report a Shift-wheel gesture on the horizontal axis.
        let delta = abs(dx) > abs(dy) ? dx : dy
        guard delta != 0 else { return nil }
        if !command { return .panTime(-delta * (precise ? 1 : 36)) }
        let factor = exp2(min(2, max(-2, delta * (precise ? 0.015 : 0.15))))
        return action(factor: factor, shift: shift)
    }

    static func pinchAction(magnification: Double, shift: Bool) -> Action? {
        action(factor: 1 + magnification, shift: shift)
    }

    private static func action(factor: Double, shift: Bool) -> Action? {
        guard factor.isFinite, factor > 0, factor != 1 else { return nil }
        return shift ? .tracks(factor) : .time(factor)
    }

    static func offset(
        from offset: Double, at pointer: Double, oldScale: Double, newScale: Double,
        duration: Double, viewport: Double
    ) -> Double {
        let proposed = (offset + pointer) / oldScale * newScale - pointer
        return min(max(0, duration * newScale - viewport), max(0, proposed))
    }
}

struct EditorNavigation: ViewModifier {
    struct Playhead: Equatable {
        let frame: UInt64
        let x: Double
        let playing: Bool
        let looping: Bool
    }

    private final class Motion {
        var geometry: ScrollGeometry?
        var zoomOffset: Double?
        var follow = TimelinePlayheadFollow()
        var panning = false
        var touchPanOrigin: CGPoint?
        var touchSelecting = false
    }

    private struct LiveFollow: View {
        let read: () -> Playhead
        let update: (Playhead) -> Void

        var body: some View {
            Color.clear.onChange(of: read(), initial: true) { _, playhead in update(playhead) }
                .allowsHitTesting(false)
        }
    }

    @Binding var position: ScrollPosition
    @Binding var zoom: Double
    let range: ClosedRange<Double>
    var pinnedWidth: Double = 0
    var rulerHeight: CGFloat = 0
    var navigationEnabled = true
    var pianoRollHeader: CGFloat? = nil
    var touchNavigationEnabled: () -> Bool = { true }
    var touchSelection: (CGPoint, WorkspaceZoom.TouchPhase) -> Void = { _, _ in }
    var selectedNoteCount: () -> Int = { 0 }
    var verticalZoom: ((Double) -> Void)? = nil
    var livePlayhead: (() -> Playhead)? = nil
    var primaryClick: (CGPoint) -> Void = { _ in }
    var primaryRelease: () -> Void = {}
    var secondaryClick: (CGPoint) -> Void = { _ in }
    @State private var motion = Motion()

    func body(content: Content) -> some View {
        content
            .scrollPosition($position)
            .onScrollGeometryChange(for: ScrollGeometry.self) { $0 } action: { _, value in
                motion.geometry = value
            }
            .onScrollPhaseChange { _, phase in
                motion.panning = phase == .tracking || phase == .interacting || phase == .decelerating
                if motion.panning { motion.follow.suspend() }
            }
            .onChange(of: zoom) { _, _ in
                if let zoomOffset = motion.zoomOffset {
                    position.scrollTo(x: zoomOffset, y: max(0, motion.geometry?.visibleRect.minY ?? 0))
                    motion.zoomOffset = nil
                }
            }
            .background {
                if navigationEnabled { navigationInput }
                if navigationEnabled, let livePlayhead { LiveFollow(read: livePlayhead, update: followPlayback) }
            }
    }

    @ViewBuilder private var navigationInput: some View {
#if os(iOS)
        if let pianoRollHeader {
            pianoRollNavigation(headerHeight: pianoRollHeader)
        } else {
            standardNavigationInput
        }
#else
        standardNavigationInput
#endif
    }

    private var standardNavigationInput: some View {
        // The editor may pin its ruler above the scrolling content.
        WorkspaceZoomInput(primaryClick: primaryClick, primaryRelease: primaryRelease,
                           secondaryClick: secondaryClick, handle: navigate)
            .padding(.top, -rulerHeight)
    }

#if os(iOS)
    private func pianoRollNavigation(headerHeight: CGFloat) -> TouchViewportNavigation {
        let input = TouchViewportNavigation(scope: .pianoRoll, top: headerHeight,
            selectionLeading: pinnedWidth, enabled: touchNavigationEnabled,
            pan: panPianoRoll, zoom: { _ = navigate(.time($0), at: $1) },
            select: { point, phase in
                if phase == .began {
                    motion.touchSelecting = true
                    motion.follow.suspend()
                }
                touchSelection(point, phase)
                if phase == .ended || phase == .cancelled { motion.touchSelecting = false }
            })
#if targetEnvironment(simulator)
        var fixture = input
        fixture.workflowViewport = {
            motion.geometry.map { ($0.visibleRect.origin, zoom, selectedNoteCount()) }
        }
        return fixture
#else
        return input
#endif
    }

    private func panPianoRoll(_ translation: CGPoint, phase: WorkspaceZoom.TouchPhase) {
        defer {
            if phase == .ended || phase == .cancelled { motion.touchPanOrigin = nil }
        }
        guard let geometry = motion.geometry else { return }
        if phase == .began {
            motion.follow.suspend()
            motion.touchPanOrigin = geometry.visibleRect.origin
        }
        guard phase == .began || phase == .changed || phase == .ended,
              let origin = motion.touchPanOrigin else { return }
        let next = WorkspaceZoom.panOrigin(origin, by: translation,
            limit: CGPoint(x: geometry.contentSize.width - geometry.containerSize.width,
                           y: geometry.contentSize.height - geometry.containerSize.height))
        position.scrollTo(x: next.x, y: next.y)
    }
#endif

    private func followPlayback(_ playhead: Playhead) {
        guard let geometry = motion.geometry else { return }
        let origin = geometry.visibleRect.origin
        let canScroll = !motion.panning && motion.touchPanOrigin == nil && !motion.touchSelecting && motion.zoomOffset == nil
            && SoundDeskEvent.pressedMouseButtons == 0
        if let next = motion.follow.offset(frame: playhead.frame, x: playhead.x, offset: max(0, origin.x),
                                    viewport: geometry.containerSize.width - pinnedWidth,
                                    contentWidth: geometry.contentSize.width - pinnedWidth,
                                    playing: playhead.playing, canScroll: canScroll, looping: playhead.looping) {
            if pinnedWidth > 0 { position.scrollTo(x: next, y: max(0, origin.y)) }
            else { position.scrollTo(x: next) }
        }
    }

    private func navigate(_ action: WorkspaceZoom.Action, at point: CGPoint) -> Bool {
        guard let geometry = motion.geometry else { return false }
        let size = geometry.contentSize
        let viewport = geometry.containerSize
        let origin = CGPoint(x: max(0, geometry.visibleRect.minX), y: max(0, geometry.visibleRect.minY))
        switch action {
        case .panTime(let delta):
            motion.follow.suspend()
            let x = min(max(0, size.width - viewport.width), max(0, origin.x + delta))
            position.scrollTo(x: x, y: origin.y)
        case .panTracks(let delta):
            guard size.height > viewport.height else { return false }
            motion.follow.suspend()
            let y = min(size.height - viewport.height, max(0, origin.y + delta))
            position.scrollTo(x: origin.x, y: y)
        case .time(let factor):
            let next = min(range.upperBound, max(range.lowerBound, zoom + log2(factor)))
            if next != zoom {
                motion.follow.suspend()
                motion.zoomOffset = WorkspaceZoom.offset(from: origin.x, at: max(0, point.x - pinnedWidth),
                    oldScale: 1, newScale: exp2(next - zoom), duration: max(1, size.width - pinnedWidth),
                    viewport: max(1, viewport.width - pinnedWidth))
                zoom = next
            }
        case .tracks(let factor):
            guard let verticalZoom else { return false }
            motion.follow.suspend()
            verticalZoom(factor)
        }
        return true
    }
}

#if os(macOS)
struct WorkspaceZoomInput: NSViewRepresentable {
    var pinnedScrollRegion: CGRect = .null
    var pointerHover: ((CGPoint?) -> Void)? = nil
    var pointerModifiers: (SoundDeskEvent.ModifierFlags) -> Void = { _ in }
    var modifierKeysChanged: ((SoundDeskEvent.ModifierFlags) -> Void)? = nil
    var primaryClick: (CGPoint) -> Void = { _ in }
    var primaryRelease: () -> Void = {}
    var primaryDrag: (CGPoint, SoundDeskEvent, Bool) -> Bool = { _, _, _ in false }
    var secondaryClick: (CGPoint) -> Void = { _ in }
    var contextClick: (CGPoint) -> Bool = { _ in false }
    var cancelGesture: () -> Bool = { false }
    var escape: () -> Bool = { false }
    var delete: (_ unmodified: Bool) -> Bool = { _ in false }
    var keyDown: ((SoundDeskEvent) -> Bool)? = nil
    let handle: (WorkspaceZoom.Action, CGPoint) -> Bool

    func makeNSView(context: Context) -> MonitorView { MonitorView() }

    func updateNSView(_ view: MonitorView, context: Context) {
        view.handle = handle
        view.pinnedScrollRegion = pinnedScrollRegion
        view.pointerHover = pointerHover
        view.pointerModifiers = pointerModifiers
        view.modifierKeysChanged = modifierKeysChanged
        view.primaryClick = primaryClick
        view.primaryRelease = primaryRelease
        view.primaryDrag = primaryDrag
        view.secondaryClick = secondaryClick
        view.contextClick = contextClick
        view.cancelGesture = cancelGesture
        view.escape = escape
        view.delete = delete
        view.keyDown = keyDown
    }

    static func dismantleNSView(_ view: MonitorView, coordinator: ()) {
        view.stopMonitoring()
    }

    final class MonitorView: NSView {
        var handle: ((WorkspaceZoom.Action, CGPoint) -> Bool)?
        var pinnedScrollRegion: CGRect = .null
        var pointerHover: ((CGPoint?) -> Void)?
        var pointerModifiers: ((SoundDeskEvent.ModifierFlags) -> Void)?
        var modifierKeysChanged: ((SoundDeskEvent.ModifierFlags) -> Void)?
        var primaryClick: ((CGPoint) -> Void)?
        var primaryRelease: (() -> Void)?
        var primaryDrag: ((CGPoint, SoundDeskEvent, Bool) -> Bool)?
        var contextClick: ((CGPoint) -> Bool)?
        var secondaryClick: ((CGPoint) -> Void)?
        var cancelGesture: (() -> Bool)?
        var escape: (() -> Bool)?
        var delete: ((Bool) -> Bool)?
        var keyDown: ((SoundDeskEvent) -> Bool)?
        private var monitor: Any?

        override var isFlipped: Bool { true }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stopMonitoring()
            guard window != nil else { return }
            let pointerEvents: SoundDeskEvent.EventTypeMask = [.leftMouseDown, .leftMouseDragged, .leftMouseUp]
            monitor = SoundDeskEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged, .scrollWheel, .magnify,
                                                                         .rightMouseDown, .mouseMoved, pointerEvents]) { [weak self] event in
                guard let self, let window = self.window else { return event }
                let modifiers = event.modifierFlags
                if event.type == .flagsChanged {
                    if window.isKeyWindow && (event.window === window || event.window == nil) {
                        self.modifierKeysChanged?(modifiers)
                    }
                    return event
                }
                if event.type == .mouseMoved {
                    if let hover = self.pointerHover {
                        let point = self.convert(event.locationInWindow, from: nil)
                        hover(event.window === window && window.isKeyWindow && window.attachedSheet == nil
                              && self.visibleRect.contains(point) ? point : nil)
                    }
                    return event
                }
                guard event.window === window else { return event }
                if event.type == .keyDown {
                    guard window.isKeyWindow, window.attachedSheet == nil, !SoundDeskInput.modal,
                          let key = event.charactersIgnoringModifiers else { return event }
                    if !(window.firstResponder is NSTextView), self.keyDown?(event) == true { return nil }
                    guard !event.isARepeat else { return event }
                    let shortcut = modifiers.intersection([.command, .control, .option, .shift])
                    let isEscape = key == String(KeyEquivalent.escape.character) && shortcut.isEmpty
                    if isEscape, self.cancelGesture?() == true { return nil }
                    guard !(window.firstResponder is NSTextView) else { return event }
                    if isEscape {
                        return self.escape?() == true ? nil : event
                    }
                    if event.isUnmodifiedDelete && window.firstResponder is EffectPlotInput.Monitor { return event }
                    if event.isDeleteKey, shortcut.isEmpty || shortcut == .command {
                        return self.delete?(shortcut.isEmpty) == true ? nil : event
                    }
                    return event
                }
                let point = self.convert(event.locationInWindow, from: nil)
                if event.type == .rightMouseDown || (event.type == .leftMouseDown && modifiers.contains(.control)) {
                    if self.visibleRect.contains(point) {
                        if self.contextClick?(point) == true { return nil }
                        self.secondaryClick?(point)
                    }
                    return event
                }
                if event.type == .leftMouseDown || event.type == .leftMouseDragged || event.type == .leftMouseUp {
                    if event.type == .leftMouseDown && self.visibleRect.contains(point) { self.primaryClick?(point) }
                    if event.type != .leftMouseDown, self.primaryDrag?(point, event, event.type == .leftMouseUp) == true {
                        return nil
                    }
                    if event.type == .leftMouseUp { self.primaryRelease?() }
                    self.pointerModifiers?(modifiers)
                    return event
                }
                return self.navigate(event, at: point) ? nil : event
            }
        }

        func navigate(_ event: SoundDeskEvent, at point: CGPoint) -> Bool {
            let modifiers = event.modifierFlags
            guard visibleRect.contains(point),
                  modifiers.intersection([.control, .option]).isEmpty else { return false }
            let shift = modifiers.contains(.shift)
            let command = modifiers.contains(.command)
            let action: WorkspaceZoom.Action? = if event.type == .magnify {
                command ? nil : WorkspaceZoom.pinchAction(magnification: event.magnification, shift: shift)
            } else {
                WorkspaceZoom.wheelAction(
                    dx: event.scrollingDeltaX, dy: event.scrollingDeltaY,
                    precise: event.hasPreciseScrollingDeltas, shift: shift, command: command,
                    overPinnedLanes: pinnedScrollRegion.contains(point)
                )
            }
            guard let action else { return false }
            return handle?(action, point) == true
        }

        func stopMonitoring() {
            if let monitor {
                SoundDeskEvent.removeMonitor(monitor)
                self.monitor = nil
            }
        }
    }
}

extension SoundDeskEvent {
    var isDeleteKey: Bool {
        guard let key = charactersIgnoringModifiers else { return false }
        return [String(KeyEquivalent.delete.character), "\u{8}", "\u{7f}", "\u{f728}"].contains(key)
    }

    var isUnmodifiedDelete: Bool {
        isDeleteKey && modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty
    }
}
#else
struct WorkspaceZoomInput: View {
    var pointerModifiers: (SoundDeskEvent.ModifierFlags) -> Void = { _ in }
    var modifierKeysChanged: ((SoundDeskEvent.ModifierFlags) -> Void)? = nil
    var primaryClick: (CGPoint) -> Void = { _ in }
    var primaryRelease: () -> Void = {}
    var primaryDrag: (CGPoint, SoundDeskEvent, Bool) -> Bool = { _, _, _ in false }
    var secondaryClick: (CGPoint) -> Void = { _ in }
    var contextClick: (CGPoint) -> Bool = { _ in false }
    var cancelGesture: () -> Bool = { false }
    var escape: () -> Bool = { false }
    var delete: (_ unmodified: Bool) -> Bool = { _ in false }
    let handle: (WorkspaceZoom.Action, CGPoint) -> Bool
    var body: some View {
        TouchZoom(handle: handle)
    }
}
#endif

struct FitZoomControls: View {
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowDisplay) private var workflowDisplay
#endif
    struct Axis {
        let value: Binding<Double>
        let range: ClosedRange<Double>
        let label: String
        var increment: Double? = nil
        var pointerValue: ((Double) -> Double)? = nil
    }

    let fitLabel: String
    let fitEnabled: Bool
    let accent: Color
    var vertical: Axis? = nil
    let horizontal: Axis
    var compact = false
    var railWidth: CGFloat? = nil
    let fit: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            Button(action: fit) {
                HStack(spacing: 1) {
                    fitEdge
                    Image(systemName: "arrow.left.and.right").font(.system(size: 10, weight: .medium))
                    fitEdge
                }
                .frame(width: 28, height: 24)
            }
            .buttonStyle(SoundDeskControlStyle())
            .help(fitLabel)
            .accessibilityLabel(fitLabel)
            .disabled(!fitEnabled)
#if WORKFLOW_EVIDENCE
            .onGeometryChange(for: CGPoint?.self) { geometry in
                guard fitEnabled, fitLabel == "Fit Clip" else { return nil }
                let frame = geometry.frame(in: .global)
                return CGPoint(x: frame.midX, y: frame.midY)
            } action: { point in
                if fitLabel == "Fit Clip" { workflowDisplay?.workflowFitClipButton = point }
            }
#endif
            Divider().frame(height: 20)
            HStack(spacing: 6) {
                if let vertical {
                    slider(vertical, icon: "arrow.up.and.down")
                    Divider().frame(height: 12)
                }
                slider(horizontal, icon: "arrow.left.and.right")
            }
            .padding(.horizontal, 8)
            .background(.quaternary, in: .capsule)
        }
        .font(.system(.subheadline, design: .monospaced).weight(.medium))
        .fixedSize()
        .accessibilityElement(children: .contain)
    }

    private var fitEdge: some View {
        Image(systemName: "minus").font(.system(size: 12, weight: .medium))
            .rotationEffect(.degrees(90)).frame(width: 3)
    }

    private func slider(_ axis: Axis, icon: String) -> some View {
        HStack(spacing: 4) {
            Image(systemName: icon).accessibilityHidden(true)
            ZoomSlider(value: axis.value, range: axis.range, label: axis.label, accent: accent,
                               increment: axis.increment, pointerValue: axis.pointerValue)
                .frame(width: railWidth ?? (compact ? 46 : 64))
        }
    }
}

struct ZoomSlider: View {
    @Binding var value: Double
    let range: ClosedRange<Double>
    let label: String
    let accent: Color
    var increment: Double? = nil
    var pointerValue: ((Double) -> Double)? = nil
    var onEditingChanged: ((Bool) -> Void)? = nil
    @FocusState private var focused: Bool
    @GestureState private var dragging = false
    @State private var snapFeedback = TimelineSnapFeedback<Double>()
    @State private var editing = false

    private let thumbWidth = 18.0
    private let thumbHeight = 14.0
    private var step: Double { increment ?? (range.upperBound - range.lowerBound) / 100 }

    var body: some View {
        GeometryReader { geometry in
            let travel = max(1, geometry.size.width - thumbWidth)
            let fill = travel * (value - range.lowerBound) / (range.upperBound - range.lowerBound)
            let center = thumbWidth / 2 + min(travel, max(0, fill))
            ZStack(alignment: .leading) {
                Capsule().fill(.primary.opacity(0.13)).frame(height: 4)
                Capsule()
                    .fill(accent)
                    .frame(width: center, height: 4)
                Capsule()
                    .fill(.white)
                    .overlay { Capsule().strokeBorder(.black.opacity(0.12), lineWidth: 0.5) }
                    .frame(width: thumbWidth, height: thumbHeight)
                    .offset(x: center - thumbWidth / 2)
            }
            .frame(maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .updating($dragging) { _, active, _ in active = true }
                .onChanged { drag in
                    if !editing, let onEditingChanged {
                        editing = true
                        onEditingChanged(true)
                    }
                    focused = true
                    setPointerValue(at: drag.location.x, travel: travel)
                }
                .onEnded { drag in
                    setPointerValue(at: drag.location.x, travel: travel)
                    finishEditing()
                })
            .onChange(of: dragging) { _, active in
                if !active {
                    snapFeedback.reset()
                    finishEditing()
                }
            }
        }
        .frame(height: 24)
        .focusable()
        .focused($focused)
        .onKeyPress(.leftArrow) { setValue(value - step); return .handled }
        .onKeyPress(.rightArrow) { setValue(value + step); return .handled }
        .accessibilityRepresentation {
            Slider(value: $value, in: range, step: step) { Text(label) }
        }
        .help(label)
    }

    private func setValue(_ proposed: Double) {
        value = min(range.upperBound, max(range.lowerBound, proposed))
    }

    private func finishEditing() {
        guard editing else { return }
        editing = false
        onEditingChanged?(false)
    }

    private func setPointerValue(at x: CGFloat, travel: CGFloat) {
        let fraction = (x - thumbWidth / 2) / travel
        let proposed = min(range.upperBound, max(range.lowerBound,
                           range.lowerBound + fraction * (range.upperBound - range.lowerBound)))
        let resolved = pointerValue?(proposed) ?? proposed
        snapFeedback.update(pointerValue != nil && resolved == resolved.rounded() ? resolved : nil)
        setValue(resolved)
    }
}

struct MixToggle: View {
    static let cornerRadius: CGFloat = 4
    static let soloFill = Color.yellow.opacity(0.28)

    let symbol: String
    let label: String
    var tooltip: String? = nil
    @Binding var isOn: Bool
    let fill: Color
    var isSegment = false
    var size: CGFloat = 22
    var foreground: Color?
    var enabled = true

    var body: some View {
        Toggle(isOn: $isOn) {
            if let foreground {
                labelText.foregroundStyle(foreground)
            } else {
                labelText
            }
        }
        .toggleStyle(.button)
        .buttonStyle(SoundDeskControlStyle(cornerRadius: isSegment ? 0 : Self.cornerRadius,
                                         selectionFill: isOn ? fill : nil, drawsSurface: !isSegment))
        .disabled(!enabled)
        .help(tooltip ?? label)
        .accessibilityLabel(label)
    }

    private var labelText: some View {
        Text(symbol).font(.system(size: 10, weight: .semibold)).frame(width: size, height: size)
    }

}

struct MixTogglePair: View {
    let label: String
    let leading: MixToggle
    let trailing: MixToggle
    @Environment(\.soundDeskThemePalette) private var palette

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: MixToggle.cornerRadius)
        HStack(spacing: 0) {
            leading
            Rectangle().fill(.primary.opacity(0.28)).frame(width: 1, height: 10).accessibilityHidden(true)
            trailing
        }
        .background(palette?.color("button_background") ?? SoundDeskControlStyle.surface, in: shape)
        .clipShape(shape)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }
}

struct SoundDeskControlStyle: ButtonStyle {
    static let surface = Color.primary.opacity(0.10)
    static let segmentLabelSize: CGFloat = 11

    var cornerRadius: CGFloat = 6
    var selectionFill: Color?
    var drawsSurface = true

    func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration, cornerRadius: cornerRadius, selectionFill: selectionFill,
             drawsSurface: drawsSurface)
    }

    private struct Face: View {
        let configuration: Configuration
        let cornerRadius: CGFloat
        let selectionFill: Color?
        let drawsSurface: Bool

        @Environment(\.isEnabled) private var isEnabled
        @Environment(\.soundDeskThemePalette) private var palette
        @State private var hovered = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: cornerRadius)
            let idle = palette?.color("text") ?? .primary
            let hover = palette?.color("hover_text") ?? idle
            return configuration.label
                .foregroundStyle(isEnabled ? (hovered ? hover : idle) : .primary.opacity(0.35))
                .background {
                    if drawsSurface {
                        shape.fill(palette?.color("button_background") ?? SoundDeskControlStyle.surface)
                    }
                    if let selectionFill {
                        shape.fill(selectionFill)
                    }
                    if isEnabled && (hovered || configuration.isPressed) {
                        shape.fill(Color.primary.opacity(configuration.isPressed ? 0.13 : 0.06))
                    }
                }
                .contentShape(shape)
                .onHover { hovered = $0 }
        }
    }
}
