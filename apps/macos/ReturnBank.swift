import SwiftUI

func trackHeaderRevealOffset(row: Int, rowHeight: CGFloat, offset: CGFloat, viewportHeight: CGFloat) -> CGFloat? {
    guard viewportHeight > 0 else { return nil }
    let top = CGFloat(row) * rowHeight
    if top < offset { return top }
    if top + rowHeight > offset + viewportHeight {
        // Align an oversized row at the top rather than chasing its bottom.
        let reveal = viewportHeight < rowHeight ? top : top + rowHeight - viewportHeight
        return reveal == offset ? nil : reveal
    }
    return nil
}

struct ReturnBankLayout {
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
