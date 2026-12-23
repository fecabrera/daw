#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct SoundDeskPageFrame: ViewModifier {
    enum FullScreen: String, CaseIterable {
        case keep
        case hide

        var label: String {
            switch self {
            case .keep: "Keep frame"
            case .hide: "Hide frame"
            }
        }
    }

    struct Settings {
        var enabled = SoundDeskDefaults.shared.pageFrameEnabled
        var tinted = false
        var tintStrength = 18.0
        var width = SoundDeskDefaults.shared.pageFrameWidth
        var corners = SoundDeskDefaults.shared.pageFrameCorners
        var fullScreen = FullScreen.keep

        func tint(using accent: Color) -> Color {
            tinted ? accent.opacity(tintStrength / 100) : .clear
        }
    }

    struct Layout {
        var visible = false
        var fullScreen = false
        var width = SoundDeskDefaults.shared.pageFrameWidth
        var corners = SoundDeskDefaults.shared.pageFrameCorners

        func topPadding(topBarHeight: Double?) -> Double {
            guard visible, let topBarHeight else { return 0 }
            return max(0, width - topBarHeight)
        }
    }

    let settings: Settings
    let accent: Color

    @State private var isFullScreen = false
    @State private var topBarHeight: Double?

    func body(content: Content) -> some View {
        let visible = settings.enabled && (!isFullScreen || settings.fullScreen == .keep)
        let layout = Layout(visible: visible, fullScreen: isFullScreen, width: settings.width, corners: settings.corners)
        content
            .environment(\.soundDeskFrameLayout, layout)
            .padding([.horizontal, .bottom], visible ? layout.width : 0)
            .padding(.top, layout.topPadding(topBarHeight: topBarHeight))
            .background {
                if visible {
                    FrameSurface(tint: settings.tint(using: accent))
                        .ignoresSafeArea(edges: .top)
#if os(iOS)
                        .ignoresSafeArea(.container, edges: .bottom)
#endif
                }
            }
#if os(macOS)
            .toolbarBackgroundVisibility(visible ? .hidden : .automatic, for: .windowToolbar)
            .background {
                WindowLayoutObserver { fullScreen, barHeight in
                    isFullScreen = fullScreen
                    topBarHeight = barHeight
                }
                    .frame(width: 0, height: 0)
                    .accessibilityHidden(true)
            }
#else
            .background { WindowLayoutObserver(fullScreen: $isFullScreen).allowsHitTesting(false) }
#endif
    }

#if os(iOS)
    private struct WindowLayoutObserver: UIViewRepresentable {
        @Binding var fullScreen: Bool
        func makeUIView(context: Context) -> Observer { Observer() }
        func updateUIView(_ view: Observer, context: Context) {
            view.changed = { fullScreen = $0 }
        }

        final class Observer: UIView {
            var changed: ((Bool) -> Void)?
            private var previous: Bool?
            override func layoutSubviews() {
                super.layoutSubviews()
                guard let window, let scene = window.windowScene else { return }
                let full = window.bounds.size == scene.screen.bounds.size
                guard previous != full else { return }
                previous = full
                DispatchQueue.main.async { [weak self] in self?.changed?(full) }
            }
        }
    }
#endif

#if os(macOS)
    private struct WindowLayoutObserver: NSViewRepresentable {
        let changed: (Bool, Double) -> Void

        func makeNSView(context: Context) -> Observer {
            let view = Observer()
            view.changed = changed
            return view
        }

        func updateNSView(_ view: Observer, context: Context) {
            view.changed = changed
        }

        final class Observer: NSView {
            var changed: ((Bool, Double) -> Void)?
            private var contentLayout: NSKeyValueObservation?

            override func viewDidMoveToWindow() {
                super.viewDidMoveToWindow()
                let center = NotificationCenter.default
                center.removeObserver(self)
                contentLayout = nil

                if let window {
                    for name in [NSWindow.didEnterFullScreenNotification, NSWindow.didExitFullScreenNotification] {
                        center.addObserver(self, selector: #selector(fullScreenChanged(_:)), name: name, object: window)
                    }
                    contentLayout = window.observe(\.contentLayoutRect) { [weak self] _, _ in
                        DispatchQueue.main.async { [weak self] in self?.publish() }
                    }
                }
                // Joining a window can happen during a SwiftUI view update.
                DispatchQueue.main.async { [weak self] in self?.publish() }
            }

            @objc private func fullScreenChanged(_ notification: Notification) {
                publish()
            }

            private func publish() {
                guard let window else { return }
                let topBarHeight = max(0, window.frame.height - window.contentLayoutRect.maxY)
                changed?(window.styleMask.contains(.fullScreen), topBarHeight)
            }
        }
    }
#endif
}

struct FrameSurface: View {
    let tint: Color

    var body: some View {
        Rectangle().fill(.bar).overlay(tint)
    }
}

extension EnvironmentValues {
    @Entry var soundDeskFrameLayout = SoundDeskPageFrame.Layout()
}

extension View {
    func soundDeskCard(corners: CGFloat, visible: Bool) -> some View {
        let card = RoundedRectangle(cornerRadius: visible ? corners : 0)
        return clipShape(card)
            .overlay {
                if visible {
                    card.strokeBorder(.primary.opacity(0.12), lineWidth: 1)
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
            .shadow(color: visible ? .black.opacity(0.18) : .clear, radius: 6, y: 2)
    }
}
