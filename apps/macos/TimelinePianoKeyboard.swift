import Foundation

enum TimelineMIDIPitch {
    static let names = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]

    static func name(_ pitch: Int) -> String {
        "\(names[pitch % 12])\(pitch / 12 - 1)"
    }

    static func spokenName(_ pitch: Int) -> String {
        let name = names[pitch % 12].replacingOccurrences(of: "#", with: " sharp")
        let octave = pitch / 12 - 1
        let spokenOctave = octave < 0 ? "minus \(-octave)" : String(octave)
        return "\(name) \(spokenOctave)"
    }

    static func previewPitch(_ pitch: Int, transpose: Int) -> Int {
        min(127, max(0, pitch + transpose))
    }
}

struct TimelinePianoKeyboard {
    static let pitches = 0...127

    let width: CGFloat
    let rowHeight: CGFloat

    var height: CGFloat { rowHeight * CGFloat(Self.pitches.count) }

    static func isBlack(_ pitch: Int) -> Bool { [1, 3, 6, 8, 10].contains(pitch % 12) }

    func rowY(_ pitch: Int) -> CGFloat { CGFloat(Self.pitches.upperBound - pitch) * rowHeight }

    func keyBounds(_ pitch: Int) -> CGRect {
        let y = rowY(pitch)
        if Self.isBlack(pitch) { return CGRect(x: 0, y: y, width: width / 2, height: rowHeight) }
        let above = pitch < Self.pitches.upperBound && Self.isBlack(pitch + 1) ? rowHeight / 2 : 0
        let below = pitch > Self.pitches.lowerBound && Self.isBlack(pitch - 1) ? rowHeight / 2 : 0
        return CGRect(x: 0, y: y - above, width: width, height: rowHeight + above + below)
    }

    func pitch(at point: CGPoint) -> Int {
        let row = Int(min(CGFloat(Self.pitches.upperBound), max(0, floor(point.y / rowHeight))))
        let pitch = Self.pitches.upperBound - row
        guard Self.isBlack(pitch) else { return pitch }
        let key = keyBounds(pitch)
        guard point.x >= key.maxX else { return pitch }
        return point.y >= key.midY ? pitch - 1 : pitch + 1
    }

    func offset(revealing pitch: Int, from offset: CGFloat, viewport: CGFloat) -> CGFloat? {
        guard viewport > 0 else { return nil }
        let key = keyBounds(pitch)
        let target: CGFloat
        if key.minY < offset { target = key.minY }
        else if key.maxY > offset + viewport { target = key.maxY - viewport }
        else { return nil }
        return min(max(0, height - viewport), max(0, target))
    }
}
