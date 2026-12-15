import SwiftUI

struct TimelineReturnBankLayout {
    let rowCount: Int
    let rowHeight: CGFloat
    let workspaceHeight: CGFloat
    let headerHeight: CGFloat
    let masterHeight: CGFloat
    let preferredHeight: CGFloat

    var height: CGFloat {
        let available = max(0, workspaceHeight - masterHeight)
        return max(0, min(preferredHeight, CGFloat(rowCount) * rowHeight,
                          available * 0.4, available - headerHeight - 60))
    }

    var top: CGFloat { workspaceHeight - masterHeight - height }

    func row(at y: CGFloat, scrollOffset: CGFloat) -> Int? {
        guard (top..<(top + height)).contains(y) else { return nil }
        let index = Int((y - top + max(0, scrollOffset)) / rowHeight)
        return (0..<rowCount).contains(index) ? index : nil
    }
}
