import SwiftUI

enum TimelineLaneMetrics {
    static let unitHeight = TimelineUnitStyle.unitHeight
    static let horizontalInset: CGFloat = 16
    static let verticalInset: CGFloat = 13
    static let headerHeight: CGFloat = 34
    static let height = headerHeight + 1 + unitHeight + 2 * verticalInset
    static let actionSize: CGFloat = 24
}

struct TimelineLaneFrame<Actions: View, Content: View>: View {
    let title: String
    var subtitle: String?
    let icon: String
    let background: Color
    let border: Color
    var outlined = true
    var onScroll: ((CGRect) -> Void)?
    @ViewBuilder let actions: () -> Actions
    @ViewBuilder let content: (CGFloat) -> Content

    var body: some View {
        let outline = RoundedRectangle(cornerRadius: outlined ? 8 : 0)
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Label(title, systemImage: icon).font(.system(size: 12, weight: .semibold))
                if let subtitle {
                    Divider().frame(height: 16)
                    Text(subtitle).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer()
                actions()
            }
            .controlSize(.small)
            .padding(.horizontal, 12)
            .frame(height: TimelineLaneMetrics.headerHeight)
            Rectangle().fill(border).frame(height: 1)
            GeometryReader { viewport in
                ScrollView(.horizontal) {
                    let contentWidth = max(0, viewport.size.width - 2 * TimelineLaneMetrics.horizontalInset)
                    content(contentWidth)
                        .frame(height: TimelineLaneMetrics.unitHeight, alignment: .topLeading)
                        .padding(.horizontal, TimelineLaneMetrics.horizontalInset)
                        .padding(.vertical, TimelineLaneMetrics.verticalInset)
                }
                .scrollIndicators(.visible)
                .onScrollGeometryChange(for: CGRect.self, of: { $0.visibleRect }) { _, visible in onScroll?(visible) }
                .background { TimelineOverlayScrollers().accessibilityHidden(true) }
            }
        }
        .frame(height: TimelineLaneMetrics.height)
        .background(background)
        .clipShape(outline)
        .overlay {
            if outlined {
                outline.strokeBorder(border, lineWidth: 1).allowsHitTesting(false)
            }
        }
    }
}

struct TimelineLaneAction<Items: View>: View {
    let title: String
    var symbol = "plus"
    var enabled = true
    var action: (() -> Void)?
    @ViewBuilder let items: () -> Items

    var body: some View {
        Group {
            if let action {
                Button(action: action) { hitTarget }
                    .buttonStyle(TimelineControlStyle(cornerRadius: 5, drawsSurface: false))
            } else {
                Menu(content: items) { hitTarget }
                    .menuStyle(.borderlessButton)
                    .menuIndicator(.hidden)
                    .fixedSize()
            }
        }
        .frame(width: TimelineLaneMetrics.actionSize, height: TimelineLaneMetrics.actionSize)
        .overlay {
            // Native buttons and menus use different label insets.
            Image(systemName: symbol)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(enabled ? .primary : .tertiary)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
        .disabled(!enabled)
        .accessibilityLabel(title)
    }

    private var hitTarget: some View {
        Color.clear.frame(width: TimelineLaneMetrics.actionSize, height: TimelineLaneMetrics.actionSize)
            .contentShape(Rectangle())
    }
}

extension TimelineLaneAction where Items == EmptyView {
    init(_ title: String, symbol: String = "plus", enabled: Bool = true, action: @escaping () -> Void) {
        self.init(title: title, symbol: symbol, enabled: enabled, action: action) { EmptyView() }
    }
}
