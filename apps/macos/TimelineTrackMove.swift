import Foundation

struct TrackEdit: Encodable {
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
    var targets: [SoundDeskProject.Row.ID]?
    var mute: Bool?
    var send: MixerSendEdit?
    var index: Int?
    var midiInput: SoundDeskProject.Track.MIDIInput?
    var pitch: UInt8?
    var stops: [UUID]?
}

struct MixerSendEdit: Encodable {
    enum Operation: String, Encodable { case add, update, remove }

    let operation: Operation
    var id: UUID?
    var returnId: UUID?
    var enabled: Bool?
    var gainDb: Double?
    var tap: SoundDeskProject.Send.Tap?
}

struct MixerTrackOrder {
    let pressedRow: Int
    let firstRow: Int
    let source: Int
    let selection: [SoundDeskProject.Row.ID]
    let movingBranches: [Range<Int>]
    let movingRows: [Int]
    let remainingRows: [Int]
    let remainingPositions: [Int: Int]

    init?(at pressedRow: Int, in rows: [SoundDeskProject.Row], selected: Set<SoundDeskProject.Row.ID>) {
        let pressed = rows[pressedRow].id
        let selected = selected.contains(pressed) ? selected : [pressed]
        var span = rows.indices
        if pressed.subtrack != nil {
            guard let beat = rows[..<pressedRow].lastIndex(where: { $0.id.subtrack == nil }) else { return nil }
            span = (beat + 1)..<Self.branchEnd(at: beat, in: rows)
        }

        var selection: [SoundDeskProject.Row.ID] = []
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

    static func branchEnd(at index: Int, in rows: [SoundDeskProject.Row]) -> Int {
        rows[(index + 1)...].firstIndex { $0.depth <= rows[index].depth } ?? rows.endIndex
    }
}

struct MixerTrackDrop: Equatable {
    let parent: UUID?
    let before: UUID?
    let entersGroup: Bool
}

extension MixerTrackOrder {
    func resolveProjectDrop(in rows: [SoundDeskProject.Row], tracks: [SoundDeskProject.Track],
                            trackIndices: [UUID: Int], target: Int, position: CGFloat, rowExtent: CGFloat,
                            desiredDepth: Int, forward: Bool, groupCenter: ClosedRange<CGFloat>,
                            insertsAtGroupStart: Bool, groupPosition: CGFloat? = nil,
                            acceptsGroup: (Int, Bool) -> Bool)
        -> (slot: Int?, drop: MixerTrackDrop?) {
        let order = self
        func changesParent(to parent: UUID?) -> Bool {
            order.selection.contains { row in trackIndices[row.track].map { tracks[$0].groupId != parent } == true }
        }
        // The empty area after the bank accepts a top-level drop at header height or below.
        if position >= CGFloat(rows.count) * rowExtent {
            let placement = order.remainingRows.count
            let changed = order.changesOrder(at: placement) || changesParent(to: nil)
            return (placement, changed ? .init(parent: nil, before: nil, entersGroup: false) : nil)
        }
        let groupPosition = groupPosition ?? position
        let hovered = Int(max(0, groupPosition) / rowExtent)
        let fraction = groupPosition / rowExtent - CGFloat(hovered)
        var after = target > order.source || (target == order.source && forward)
        var anchorRow = target == order.source ? order.pressedRow : order.remainingRows[after ? target - 1 : target]
        var entersGroup = false
        var insertsFirstChild = false
        if rows.indices.contains(hovered), rows[hovered].id.subtrack == nil,
           let index = trackIndices[rows[hovered].id.track], tracks[index].kind == "group",
           groupCenter.contains(fraction) {
            if acceptsGroup(rows[hovered].depth, false) {
                guard !order.containsMovingRow(hovered) else {
                    return (nil, nil)
                }
                anchorRow = hovered
                after = true
                entersGroup = true
                insertsFirstChild = insertsAtGroupStart
            }
        }

        if !entersGroup, target != order.source, target > 0 {
            let preceding = order.remainingRows[target - 1]
            let group = rows[preceding]
            if group.id.subtrack == nil, let index = trackIndices[group.id.track], tracks[index].kind == "group",
               rows.indices.contains(preceding + 1), rows[preceding + 1].depth > group.depth {
                if acceptsGroup(group.depth, true) {
                    anchorRow = preceding
                    entersGroup = true
                    insertsFirstChild = true
                }
            }
        }

        if !entersGroup {
            if rows[anchorRow].id.subtrack != nil,
               let beat = rows[..<anchorRow].lastIndex(where: { $0.id.track == rows[anchorRow].id.track && $0.id.subtrack == nil }) {
                // Beat children move as part of their parent when placing a project track.
                anchorRow = beat
            }
            while min(rows[anchorRow].depth, 3) > desiredDepth,
                  let parent = rows[..<anchorRow].lastIndex(where: { $0.depth < rows[anchorRow].depth }) {
                anchorRow = parent
            }
        }
        guard !order.containsMovingRow(anchorRow), let anchor = trackIndices[rows[anchorRow].id.track] else {
            return (nil, nil)
        }
        let parent = entersGroup ? tracks[anchor].id : tracks[anchor].groupId
        let boundary: Int
        let visibleBoundary: Int
        if insertsFirstChild {
            boundary = anchor + 1
            visibleBoundary = anchorRow + 1
        } else {
            boundary = after ? SoundDeskProject.Track.subtreeEnd(at: anchor, in: tracks) : anchor
            visibleBoundary = after ? MixerTrackOrder.branchEnd(at: anchorRow, in: rows) : anchorRow
        }
        let placement = order.remainingRows.firstIndex { $0 >= visibleBoundary } ?? order.remainingRows.count
        if order.changesOrder(at: placement) || changesParent(to: parent) {
            let before = tracks.indices.contains(boundary) ? tracks[boundary].id : nil
            return (placement, .init(parent: parent, before: before, entersGroup: entersGroup))
        }
        return (placement, nil)
    }
}

extension SoundDeskProject.Track {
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
