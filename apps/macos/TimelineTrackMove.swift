import Foundation

struct TimelineTrackEdit: Encodable {
    enum Operation: String, Encodable {
        case move, group, ungroup, rename, delete, add, duplicate, collapse, mix
        case addChild = "add_child"
        case addSubtrack = "add_subtrack"
        case duplicateSubtracks = "duplicate_subtracks"
        case deleteSubtracks = "delete_subtracks"
        case reorderSubtracks = "reorder_subtracks"
        case send
        case midiInput = "midi_input"
        case midiScale = "midi_scale"
        case beatPitch = "beat_pitch"
        case beatStops = "beat_stops"
        case reorderReturns = "reorder_returns"
    }

    let operation: Operation
    var selection: [UUID]?
    var parent: UUID?
    var before: UUID?
    var trackId: UUID?
    var subtrackId: UUID?
    var kind: String?
    var name: String?
    var collapsed: Bool?
    var targets: [TimelineProject.Row.ID]?
    var mute: Bool?
    var send: TimelineMixerSendEdit?
    var index: Int?
    var midiInput: TimelineProject.Track.MIDIInput?
    var pitch: UInt8?
    var stops: [UUID]?
}

struct TimelineMixerSendEdit: Encodable {
    enum Operation: String, Encodable { case add, update, remove }

    let operation: Operation
    var id: UUID?
    var returnId: UUID?
    var enabled: Bool?
    var gainDb: Double?
    var tap: TimelineProject.Send.Tap?
}

struct TimelineMixerTrackOrder {
    let pressedRow: Int
    let firstRow: Int
    let source: Int
    let selection: [TimelineProject.Row.ID]
    let movingBranches: [Range<Int>]
    let movingRows: [Int]
    let remainingRows: [Int]
    let remainingPositions: [Int: Int]

    init?(at pressedRow: Int, in rows: [TimelineProject.Row], selected: Set<TimelineProject.Row.ID>) {
        let pressed = rows[pressedRow].id
        let selected = selected.contains(pressed) ? selected : [pressed]
        var span = rows.indices
        if pressed.subtrack != nil {
            guard let beat = rows[..<pressedRow].lastIndex(where: { $0.id.subtrack == nil }) else { return nil }
            span = (beat + 1)..<Self.branchEnd(at: beat, in: rows)
        }

        var selection: [TimelineProject.Row.ID] = []
        var branches: [Range<Int>] = []
        var remaining: [Int] = []
        var row = span.lowerBound
        while row < span.upperBound {
            let id = rows[row].id
            if (id.subtrack == nil) == (pressed.subtrack == nil), selected.contains(id) {
                selection.append(id)
                let end = Self.branchEnd(at: row, in: rows)
                branches.append(row..<end)
                row = end
            } else {
                remaining.append(row)
                row += 1
            }
        }
        guard !branches.isEmpty, pressed.subtrack == nil || !remaining.isEmpty else { return nil }

        self.pressedRow = pressedRow
        firstRow = span.lowerBound
        source = remaining.firstIndex { $0 > pressedRow } ?? remaining.count
        self.selection = selection
        movingBranches = branches
        movingRows = branches.flatMap { $0 }
        remainingRows = remaining
        remainingPositions = Dictionary(uniqueKeysWithValues: remaining.enumerated().map { ($0.element, $0.offset) })
    }

    func changesOrder(at target: Int) -> Bool {
        let start = firstRow + target
        return movingRows.first != start || movingRows.last != start + movingRows.count - 1
    }

    func containsMovingRow(_ row: Int) -> Bool {
        row >= firstRow && row < firstRow + movingRows.count + remainingRows.count && remainingPositions[row] == nil
    }

    static func branchEnd(at index: Int, in rows: [TimelineProject.Row]) -> Int {
        rows[(index + 1)...].firstIndex { $0.depth <= rows[index].depth } ?? rows.endIndex
    }
}

struct TimelineMixerTrackDrop: Equatable {
    let parent: UUID?
    let before: UUID?
    let entersGroup: Bool
}

extension TimelineProject.Track {
    static func subtreeEnd(at index: Int, in tracks: [Self]) -> Int {
        var branch = Set([tracks[index].id])
        var end = index + 1
        while end < tracks.count, let parent = tracks[end].groupId, branch.contains(parent) {
            branch.insert(tracks[end].id)
            end += 1
        }
        return end
    }

    static func moving(_ selection: Set<UUID>, to count: Int, parent: UUID?, in tracks: [Self]) -> [Self]? {
        var moving: [Self] = []
        var moved: Set<UUID> = []
        var remaining: [Self] = []
        var insertion = 0
        for (index, original) in tracks.enumerated() {
            var track = original
            if track.color == nil { track.color = .trackColor(index) }
            let insideMovingGroup = track.groupId.map(moved.contains) == true
            if insideMovingGroup || selection.contains(track.id) {
                guard track.kind != "return" else { return nil }
                if !insideMovingGroup { track.groupId = parent }
                moving.append(track)
                moved.insert(track.id)
            } else {
                remaining.append(track)
                if index < count { insertion += 1 }
            }
        }
        guard !moving.isEmpty, !moving.contains(where: { $0.id == parent }) else { return nil }
        remaining.insert(contentsOf: moving, at: insertion)
        guard zip(tracks, remaining).contains(where: { $0.id != $1.id || $0.groupId != $1.groupId }) else {
            return nil
        }
        return remaining
    }
}
