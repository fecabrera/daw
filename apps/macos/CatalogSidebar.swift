#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct CatalogSidebar: View {
    let library: CatalogLibrary
    let assets: [SoundDeskProject.Asset]
    let headerHeight: CGFloat
    let footerHeight: CGFloat
    let background: Color
    let border: Color
    let accent: Color
    let enabled: Bool
    var effectsOnly = false
    var instrument = false
    var available: (CatalogKind, String) -> Bool = { _, _ in true }
    let componentLayers: [SoundDeskProject.Instrument.Layer]
    @Binding var componentLayer: UUID?
    let destination: (CatalogKind) -> String?
    let add: (CatalogKind, [String]) -> Void
    let audition: (String?) -> Void
    let updateDrag: (CatalogKind, [String], CGPoint) -> Void
    let finishDrag: (CGPoint) -> Void
    let cancelDrag: () -> Void

    @Binding var kind: CatalogKind
    @State private var expanded: [CatalogKind: Set<String>] = [:]
    @State private var selected: Set<String> = []
    @State private var chordRoot: String?
    private let listInset: CGFloat = 12
    @FocusState private var hasKeyboardFocus: Bool
#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
    @Environment(\.workflowCatalogFolder) private var workflowCatalogFolder
#endif

    private var folders: [CatalogLibrary.Folder] {
        let folders = library.folders(in: kind, assets: assets)
        if kind == .chords, let chordRoot { return folders.filter { $0.name == chordRoot } }
        return folders
    }

    private var visible: [CatalogLibrary.Entry] {
        folders.filter { isOpen($0.name) }.flatMap(\.entries)
    }

    private var selection: [String] {
        visible.map(\.id).filter { selected.contains($0) && available(kind, $0) }
    }

    private func canDrag(_ entry: String) -> Bool {
        available(kind, entry) || (instrument && kind == .components)
    }

    private var canUseCatalog: Bool {
        enabled && (!effectsOnly || kind == .effects || kind == .sources) && (!instrument || kind != .chords)
    }

    var body: some View {
        VStack(spacing: 0) {
            CatalogSwitcher(selection: $kind, accent: accent)
                .frame(maxWidth: .infinity)
                .frame(height: 20)
                .padding(.horizontal, 8)
                .frame(height: headerHeight)

            Rectangle().fill(border).frame(height: 1)

            if !instrument, kind == .components, let first = componentLayers.first {
                Picker("Layer", selection: Binding(get: { componentLayer ?? first.id }, set: { componentLayer = $0 })) {
                    ForEach(componentLayers) { Text($0.name).tag($0.id) }
                }
                .tint(.primary)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
            }

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(folders) { folder in
                        DisclosureGroup(isExpanded: Binding(get: { isOpen(folder.name) }, set: { setExpanded($0, for: folder) })) {
                            VStack(alignment: .leading, spacing: 0) {
                                ForEach(folder.entries) { entry in row(entry) }
                            }
                            .padding(.leading, 28)
                        } label: {
                            // The native disclosure control adds eight points to the label height.
                            catalogTreeLabel(folder.name, icon: "folder")
                                .foregroundStyle(.primary)
                                .tint(.primary)
                                .frame(maxWidth: .infinity, minHeight: 24, alignment: .leading)
                                .contentShape(Rectangle())
#if os(macOS)
                                .anchorPreference(key: CatalogRowBounds.self, value: .bounds) {
                                    .init(folders: [folder.name: $0])
                                }
#endif
#if WORKFLOW_EVIDENCE && os(macOS)
                                .background { CatalogFolderProbe(name: folder.name, isOpen: { isOpen(folder.name) }) }
#endif
                        }
                    }
                }
                .padding(.horizontal, listInset)
                .padding(.vertical, 10)
                .backgroundPreferenceValue(CatalogRowBounds.self) { bounds in
                    GeometryReader { proxy in
                        CatalogDragInput(enabled: canUseCatalog, kind: kind,
                                                 origin: proxy.frame(in: .global).origin,
                                                 rows: bounds.entries.filter { canDrag($0.key) }.mapValues { proxy[$0] }) { entry in
                            let entries = CatalogLibrary.dragSelection(from: entry, selected: selected,
                                                                               visible: visible.map(\.id).filter(canDrag))
                            if !selected.contains(entry) { selected = [entry] }
                            return entries
                        } moved: { entries, point in
                            updateDrag(kind, entries, point)
                        } ended: { point in
                            if let point { finishDrag(point) }
                            else { cancelDrag() }
                        }
#if os(macOS)
                        .onCatalogClick(activate)
                        .onFolderClick(bounds.folders.mapValues { anchor in
                            let label = proxy[anchor]
                            return CGRect(x: listInset, y: label.minY,
                                          width: max(0, label.maxX - listInset), height: label.height)
                        }) { name in
                            if let folder = folders.first(where: { $0.name == name }) {
                                setExpanded(!isOpen(name), for: folder)
                            }
                        }
#endif
#if WORKFLOW_EVIDENCE && os(macOS)
                        .onCatalogSelectionProbe { selected.contains($0) }
#endif
                        .accessibilityHidden(true)
                    }
                }
                .background { OverlayScrollers().accessibilityHidden(true) }
            }
            .focusable()
            .focused($hasKeyboardFocus)
            .focusEffectDisabled()
            .accessibilityLabel(kind.title)
            .onKeyPress(.upArrow) { moveSelection(by: -1) }
            .onKeyPress(.downArrow) { moveSelection(by: 1) }
            .onKeyPress(.return) {
                guard canUseCatalog, destination(kind) != nil, !selection.isEmpty else { return .ignored }
                add(kind, selection)
                return .handled
            }
            .onKeyPress(.escape) {
                guard !selected.isEmpty else { return .ignored }
                selected.removeAll()
                audition(nil)
                return .handled
            }

            if kind == .chords && !effectsOnly && !instrument {
                Rectangle().fill(border).frame(height: 1)
                HStack {
                    Text("Root note").font(.system(size: 13, weight: .semibold))
                    Spacer(minLength: 8)
                    Picker("Root note", selection: $chordRoot) {
                        Text("All notes").tag(nil as String?)
                        ForEach(library.chords) { folder in
                            Text(folder.name).tag(Optional(folder.name))
                        }
                    }
                    .labelsHidden()
                    .fixedSize()
                    .tint(.primary)
                }
                .padding(.horizontal, 16)
                .frame(height: footerHeight)
            }
        }
        .background(background)
        .onChange(of: kind) { _, _ in
            cancelDrag()
            selected.removeAll()
            audition(nil)
        }
        .onChange(of: chordRoot) { _, root in
            cancelDrag()
            selected.removeAll()
            if let root { expanded[.chords, default: []].insert(root) }
            audition(nil)
        }
        .onDisappear { cancelDrag(); audition(nil) }
    }

    private func isOpen(_ folder: String) -> Bool {
#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
        if let workflowCatalogFolder { return folder == workflowCatalogFolder }
#endif
        return expanded[kind, default: []].contains(folder)
    }

    private func setExpanded(_ open: Bool, for folder: CatalogLibrary.Folder) {
        guard canUseCatalog else { return }
#if os(macOS)
        var transaction = Transaction(animation: nil)
        transaction.disablesAnimations = true
        withTransaction(transaction) { updateExpansion(open, for: folder) }
#else
        updateExpansion(open, for: folder)
#endif
    }

    private func updateExpansion(_ open: Bool, for folder: CatalogLibrary.Folder) {
        if open {
            expanded[kind, default: []].insert(folder.name)
        } else {
            expanded[kind, default: []].remove(folder.name)
            selected.subtract(folder.entries.map(\.id))
        }
    }

    private func activate(_ id: String, modifiers: SoundDeskEvent.ModifierFlags, clicks: Int) {
        guard canUseCatalog else { return }
        if clicks == 2 {
            guard available(kind, id), destination(kind) != nil else { return }
            add(kind, [id])
        } else if clicks == 1 {
            select(id, extending: !modifiers.intersection([.shift, .command]).isEmpty)
        }
    }

    private func row(_ entry: CatalogLibrary.Entry) -> some View {
        catalogTreeLabel(entry.name, icon: kind == .sources ? "doc" : kind.icon)
            .lineLimit(1)
            .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading)
            .contentShape(Rectangle())
#if !os(macOS)
            .onTapGesture(count: 2) { activate(entry.id, modifiers: [], clicks: 2) }
            .onTapGesture {
                activate(entry.id, modifiers: SoundDeskInput.event?.modifierFlags ?? SoundDeskEvent.modifierFlags, clicks: 1)
            }
#endif
            .anchorPreference(key: CatalogRowBounds.self, value: .bounds) { .init(entries: [entry.id: $0]) }
            .background(selected.contains(entry.id) ? accent.opacity(0.19) : Color.clear, in: .rect(cornerRadius: 5))
            .accessibilityAddTraits(selected.contains(entry.id) ? [.isButton, .isSelected] : .isButton)
            .accessibilityAction { select(entry.id, extending: false) }
            .contextMenu {
                Button("Add to \(destination(kind) ?? "Timeline")") { add(kind, [entry.id]) }
                    .disabled(!canUseCatalog || !available(kind, entry.id) || destination(kind) == nil)
                if kind == .chords && !effectsOnly && !instrument { Button("Audition") { audition(entry.id) } }
            }
            .disabled(!canUseCatalog || !canDrag(entry.id))
    }

    private func select(_ id: String, extending: Bool) {
        guard canUseCatalog, canDrag(id) else { return }
        hasKeyboardFocus = true
        if extending {
            if selected.remove(id) == nil { selected.insert(id) }
        } else {
            selected = [id]
        }
        if kind == .chords, selected.contains(id) { audition(id) }
    }

    private func moveSelection(by amount: Int) -> KeyPress.Result {
        let entries = visible.filter { available(kind, $0.id) }
        guard canUseCatalog, !entries.isEmpty else { return .ignored }
        let current = entries.firstIndex { selected.contains($0.id) }
        let index = current.map { min(entries.count - 1, max(0, $0 + amount)) }
            ?? (amount < 0 ? entries.count - 1 : 0)
        select(entries[index].id, extending: false)
        return .handled
    }
}

private func catalogTreeLabel(_ title: String, icon: String) -> some View {
    Label {
        Text(title).font(.system(size: 11))
    } icon: {
        Image(systemName: icon).font(.system(size: 12))
    }
}

#if os(macOS)
private struct CatalogSwitcher: NSViewRepresentable {
    @Binding var selection: CatalogKind
    let accent: Color

    func makeNSView(context: Context) -> NSSegmentedControl {
        let control = NSSegmentedControl(
            labels: CatalogKind.allCases.map(\.title), trackingMode: .selectOne,
            target: context.coordinator, action: #selector(Coordinator.selectCatalog(_:))
        )
        control.controlSize = .small
        control.font = .systemFont(ofSize: 10)
        control.segmentDistribution = .fillEqually
        control.setAccessibilityLabel("Catalog")
        return control
    }

    func updateNSView(_ control: NSSegmentedControl, context: Context) {
        context.coordinator.selection = $selection
        let tint = NSColor(accent)
        if control.selectedSegmentBezelColor != tint { control.selectedSegmentBezelColor = tint }
        let index = CatalogKind.allCases.firstIndex(of: selection) ?? 0
        if control.selectedSegment != index { control.selectedSegment = index }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSSegmentedControl, context: Context) -> CGSize? {
        CGSize(width: proposal.width ?? nsView.fittingSize.width, height: proposal.height ?? nsView.fittingSize.height)
    }

    func makeCoordinator() -> Coordinator { Coordinator(selection: $selection) }

    @MainActor
    final class Coordinator: NSObject {
        var selection: Binding<CatalogKind>

        init(selection: Binding<CatalogKind>) {
            self.selection = selection
        }

        @objc func selectCatalog(_ control: NSSegmentedControl) {
            let catalogs = CatalogKind.allCases
            if catalogs.indices.contains(control.selectedSegment) {
                selection.wrappedValue = catalogs[control.selectedSegment]
            }
        }
    }
}
#else
private struct CatalogSwitcher: View {
    @Binding var selection: CatalogKind
    let accent: Color
    var body: some View {
        Picker("Catalog", selection: $selection) {
            ForEach(CatalogKind.allCases, id: \.self) { Text($0.title).tag($0) }
        }.pickerStyle(.segmented)
    }
}
#endif

private struct CatalogRowBounds: PreferenceKey {
    var entries: [String: Anchor<CGRect>] = [:]
    var folders: [String: Anchor<CGRect>] = [:]

    static let defaultValue = Self()

    static func reduce(value: inout Self, nextValue: () -> Self) {
        let next = nextValue()
        value.entries.merge(next.entries, uniquingKeysWith: { _, latest in latest })
        value.folders.merge(next.folders, uniquingKeysWith: { _, latest in latest })
    }
}

#if WORKFLOW_EVIDENCE && os(macOS)
struct CatalogFolderProbe: NSViewRepresentable {
    let name: String
    let isOpen: () -> Bool

    func makeNSView(context: Context) -> LabelView { LabelView() }
    func updateNSView(_ view: LabelView, context: Context) {
        view.name = name
        view.isOpen = isOpen
    }

    final class LabelView: NSView {
        var name = ""
        var isOpen: (() -> Bool)?

        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        static func find(_ name: String, in view: NSView) -> LabelView? {
            if let label = view as? LabelView, label.name == name, !label.visibleRect.isEmpty { return label }
            return view.subviews.lazy.compactMap { find(name, in: $0) }.first
        }
    }
}
#endif

#if os(macOS)
struct CatalogDragInput: NSViewRepresentable {
    let enabled: Bool
    let kind: CatalogKind
    let origin: CGPoint
    let rows: [String: CGRect]
    let selection: (String) -> [String]
    let moved: ([String], CGPoint) -> Void
    let ended: (CGPoint?) -> Void
    var click: ((String, NSEvent.ModifierFlags, Int) -> Void)? = nil
    var folders: [String: CGRect] = [:]
    var toggleFolder: ((String) -> Void)? = nil
#if WORKFLOW_EVIDENCE
    var selectionProbe: ((String) -> Bool)? = nil
#endif

    func onCatalogClick(_ action: @escaping (String, NSEvent.ModifierFlags, Int) -> Void) -> Self {
        var input = self
        input.click = action
        return input
    }

    func onFolderClick(_ folders: [String: CGRect], toggle: @escaping (String) -> Void) -> Self {
        var input = self
        input.folders = folders
        input.toggleFolder = toggle
        return input
    }

#if WORKFLOW_EVIDENCE
    func onCatalogSelectionProbe(_ probe: @escaping (String) -> Bool) -> Self {
        var input = self
        input.selectionProbe = probe
        return input
    }
#endif

    func makeNSView(context: Context) -> Monitor { Monitor() }

    func updateNSView(_ view: Monitor, context: Context) {
        if view.kind != kind { view.reset() }
        view.enabled = enabled
        view.kind = kind
        view.origin = origin
        view.rows = rows
        view.selection = selection
        view.moved = moved
        view.ended = ended
        view.click = click
        view.folders = folders
        view.toggleFolder = toggleFolder
#if WORKFLOW_EVIDENCE
        view.workflowIsSelected = selectionProbe
#endif
    }

    static func dismantleNSView(_ view: Monitor, coordinator: ()) {
        view.stop()
    }

    final class Monitor: NSView {
        var enabled = false
        var kind = CatalogKind.effects
        var origin = CGPoint.zero
        var rows: [String: CGRect] = [:]
        var selection: ((String) -> [String])?
        var moved: (([String], CGPoint) -> Void)?
        var ended: ((CGPoint?) -> Void)?
        var click: ((String, NSEvent.ModifierFlags, Int) -> Void)?
        var folders: [String: CGRect] = [:]
        var toggleFolder: ((String) -> Void)?
        private var monitor: Any?
        private var lossOfFocus: NSObjectProtocol?

        private enum Target {
            case entry(String)
            case folder(String)
        }

        private struct Press {
            let target: Target
            let point: CGPoint
            let modifiers: NSEvent.ModifierFlags
            let clicks: Int
            var cancelled = false

            func moved(to position: CGPoint) -> Bool {
                hypot(point.x - position.x, point.y - position.y) >= 4
            }
        }

        private var press: Press?
        private var entries: [String] = []

        override var isFlipped: Bool { true }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

#if WORKFLOW_EVIDENCE
        var workflowIsSelected: ((String) -> Bool)?

        static func workflowSource(in view: NSView, entry: String, kind: CatalogKind = .components) -> Monitor? {
            if let monitor = view as? Monitor, monitor.enabled, monitor.kind == kind,
               let row = monitor.rows[entry], monitor.visibleRect.contains(CGPoint(x: row.midX, y: row.midY)) {
                return monitor
            }
            return view.subviews.lazy.compactMap { workflowSource(in: $0, entry: entry, kind: kind) }.first
        }

        func workflowEvent(_ type: NSEvent.EventType, at point: CGPoint) throws {
            guard let window, let event = NSEvent.mouseEvent(with: type, location: convert(point, to: nil),
                modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1) else {
                throw CocoaError(.featureUnsupported)
            }
            // Deliver each input to the AppKit monitors before the workflow checks its result.
            NSApp.sendEvent(event)
        }
#endif

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stop()
            guard let window else { return }
            lossOfFocus = NotificationCenter.default.addObserver(forName: NSWindow.didResignKeyNotification,
                                                                 object: window, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.cancel() }
            }
            monitor = SoundDeskEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseDragged, .leftMouseUp, .keyDown]) { [weak self] event in
                guard let self, let window = self.window, event.window === window else { return event }
                return self.handle(event)
            }
        }

        func stop() {
            if let monitor { SoundDeskEvent.removeMonitor(monitor) }
            if let lossOfFocus { NotificationCenter.default.removeObserver(lossOfFocus) }
            monitor = nil
            lossOfFocus = nil
            cancel()
        }

        func reset() {
            press = nil
            entries = []
        }

        private func cancel() {
            let wasDragging = !entries.isEmpty
            reset()
            if wasDragging { ended?(nil) }
        }

        private func handle(_ event: SoundDeskEvent) -> SoundDeskEvent? {
            let local = convert(event.locationInWindow, from: nil)
            let point = CGPoint(x: local.x + origin.x, y: local.y + origin.y)
            switch event.type {
            case .leftMouseDown:
                cancel()
                guard enabled, visibleRect.contains(local), !event.modifierFlags.contains(.control) else { return event }
                let target: Target
                if let folder = folders.first(where: { $0.value.contains(local) })?.key {
                    target = .folder(folder)
                } else if let entry = rows.first(where: { $0.value.contains(local) })?.key {
                    target = .entry(entry)
                } else {
                    return event
                }
                if let content = window?.contentView,
                   content.hitTest(content.convert(event.locationInWindow, from: nil)) is NSScroller { return event }
                press = Press(target: target, point: event.locationInWindow,
                              modifiers: event.modifierFlags, clicks: event.clickCount)
                // The catalog handles pointer clicks on the entire disclosure header.
                if case .folder = target { return nil }
            case .leftMouseDragged:
                guard let press else { return event }
                guard case .entry(let entry) = press.target else {
                    if press.moved(to: event.locationInWindow) { self.press?.cancelled = true }
                    return nil
                }
                if entries.isEmpty {
                    guard enabled, press.moved(to: event.locationInWindow),
                          let selection = selection?(entry), !selection.isEmpty else { return event }
                    entries = selection
                }
                moved?(entries, point)
                return nil
            case .leftMouseUp:
                let candidate = press
                let wasDragging = !entries.isEmpty
                reset()
                if wasDragging {
                    ended?(point)
                    return nil
                }
                if let candidate {
                    let clicked = enabled && !candidate.cancelled && visibleRect.contains(local)
                        && !candidate.moved(to: event.locationInWindow)
                    switch candidate.target {
                    case .folder(let name):
                        if clicked, folders[name]?.contains(local) == true { toggleFolder?(name) }
                        return nil
                    case .entry(let entry):
                        if clicked, rows[entry]?.contains(local) == true {
                            click?(entry, candidate.modifiers, candidate.clicks)
                        }
                    }
                }
            case .keyDown where event.keyCode == 53 && press != nil:
                cancel()
                return nil
            default: break
            }
            return event
        }
    }
}
#else
struct CatalogDragPreview: View {
    let title: String
    let kind: CatalogKind
    let count: Int
    let background: Color
    let border: Color
    let location: () -> CGPoint

    var body: some View {
        GeometryReader { proxy in
            let origin = proxy.frame(in: .global).origin
            let point = location()
            let width = min(176, max(0, proxy.size.width - 12))
            let height: CGFloat = 32
            let x = min(max(6, point.x - origin.x + 14), max(6, proxy.size.width - width - 6))
            let y = min(max(6, point.y - origin.y - height - 12), max(6, proxy.size.height - height - 6))
            HStack(spacing: 8) {
                catalogTreeLabel(title, icon: kind == .sources ? "doc" : kind.icon)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if count > 1 {
                    Text(count, format: .number).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 10)
            .frame(width: width, height: height)
            .background(background, in: .rect(cornerRadius: 6))
            .overlay { RoundedRectangle(cornerRadius: 6).strokeBorder(border) }
            .shadow(color: .black.opacity(0.28), radius: 8, x: 0, y: 3)
            .offset(x: x, y: y)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

struct CatalogDragInput: UIViewRepresentable {
    let enabled: Bool
    let kind: CatalogKind
    let origin: CGPoint
    let rows: [String: CGRect]
    let selection: (String) -> [String]
    let moved: ([String], CGPoint) -> Void
    let ended: (CGPoint?) -> Void

    func makeUIView(context: Context) -> Surface { Surface() }

    func updateUIView(_ view: Surface, context: Context) {
        if view.input?.kind != kind { view.reset() }
        view.input = self
    }

    static func dismantleUIView(_ view: Surface, coordinator: ()) {
        view.detach()
        view.input = nil
    }

    final class Surface: UIView, UIGestureRecognizerDelegate {
        var input: CatalogDragInput?
        private var pressedEntry: String?
        private var entries: [String] = []
        private lazy var pan = UIPanGestureRecognizer(target: self, action: #selector(drag(_:)))

        override func didMoveToWindow() {
            super.didMoveToWindow()
            detach()
            guard let window else { return }
            isUserInteractionEnabled = false
            pan.delegate = self
            pan.maximumNumberOfTouches = 1
            window.addGestureRecognizer(pan)
        }

        func detach() {
            pan.view?.removeGestureRecognizer(pan)
            finish(at: nil)
        }

        func reset() {
            pressedEntry = nil
            entries.removeAll()
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            guard pan.state == .possible, pressedEntry == nil || pan.numberOfTouches == 0 else { return false }
            return prepare(at: touch.location(in: self))
        }

        override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
            canBegin(velocity: pan.velocity(in: self))
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer,
                               shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            // Give an outward drag first choice. Vertical motion still scrolls the list.
            guard let scrollView = other.view as? UIScrollView else { return false }
            return other === scrollView.panGestureRecognizer && isDescendant(of: scrollView)
        }

        private func prepare(at point: CGPoint) -> Bool {
            pressedEntry = nil
            guard let input, input.enabled, !SoundDeskInput.modal, bounds.contains(point) else { return false }
            var ancestor = superview
            while let view = ancestor {
                if view.clipsToBounds && !view.bounds.contains(convert(point, to: view)) { return false }
                ancestor = view.superview
            }
            pressedEntry = input.rows.first { $0.value.contains(point) }?.key
            return pressedEntry != nil
        }

        private func canBegin(velocity: CGPoint) -> Bool {
            input?.enabled == true && pressedEntry != nil && velocity.x > abs(velocity.y)
        }

        private func begin(at point: CGPoint) {
            guard let input, let pressedEntry else { return }
            entries = input.selection(pressedEntry)
            move(to: point)
        }

        private func move(to point: CGPoint) {
            guard !entries.isEmpty, let input, input.enabled else { return }
            input.moved(entries, global(point, origin: input.origin))
        }

        private func finish(at point: CGPoint?) {
            let active = !entries.isEmpty
            reset()
            guard active, let input else { return }
            input.ended(input.enabled ? point.map { global($0, origin: input.origin) } : nil)
        }

        private func global(_ point: CGPoint, origin: CGPoint) -> CGPoint {
            CGPoint(x: point.x + origin.x, y: point.y + origin.y)
        }

        @objc private func drag(_ gesture: UIPanGestureRecognizer) {
            let point = gesture.location(in: self)
            switch gesture.state {
            case .began: begin(at: point)
            case .changed: move(to: point)
            case .ended: finish(at: point)
            case .cancelled, .failed: finish(at: nil)
            default: break
            }
        }

#if targetEnvironment(simulator)
        static func forWorkflow(_ kind: CatalogKind) -> Surface? {
            UIApplication.shared.connectedScenes
                .compactMap { ($0 as? UIWindowScene)?.keyWindow }
                .flatMap { $0.gestureRecognizers ?? [] }
                .compactMap { $0.delegate as? Surface }
                .first { $0.input?.kind == kind && $0.input?.enabled == true }
        }

        func startWorkflowDrag(entry: String) -> Bool {
            guard let input, let row = input.rows[entry],
                  prepare(at: CGPoint(x: row.midX, y: row.midY)),
                  !canBegin(velocity: CGPoint(x: 0, y: 100)),
                  canBegin(velocity: CGPoint(x: 100, y: 0)) else { return false }
            begin(at: CGPoint(x: row.midX, y: row.midY))
            return !entries.isEmpty
        }

        func moveWorkflowDrag(to point: CGPoint) {
            guard let input else { return }
            move(to: CGPoint(x: point.x - input.origin.x, y: point.y - input.origin.y))
        }

        func finishWorkflowDrag(at point: CGPoint?) {
            guard let input else { return }
            finish(at: point.map { CGPoint(x: $0.x - input.origin.x, y: $0.y - input.origin.y) })
        }
#endif
    }
}

#endif
#if WORKFLOW_EVIDENCE || targetEnvironment(simulator)
extension EnvironmentValues {
    @Entry var workflowCatalogFolder: String?
}
#endif
