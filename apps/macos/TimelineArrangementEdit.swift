import Foundation

struct TimelineArrangementEdit: Encodable, Equatable {
    enum Lane: String, CaseIterable, Encodable {
        case marker, tempo, signature

        var title: String {
            switch self {
            case .marker: "Markers"
            case .tempo: "Tempo"
            case .signature: "Signature"
            }
        }

        var eventName: String {
            switch self {
            case .marker: "section"
            case .tempo: "tempo point"
            case .signature: "time signature"
            }
        }
    }

    struct Item: Hashable, Encodable {
        let lane: Lane
        let id: UUID?
    }

    enum Operation: String, Encodable { case add, edit, move, delete }
    enum Edge: String, Encodable { case left, right }

    let operation: Operation
    var lane: Lane?
    var id: UUID?
    var frame: UInt64?
    var item: Item?
    var items: [Item]?
    var name: String?
    var bpm: Double?
    var signature: SoundDeskProject.Signature?
    var selected: [UUID]?
    var delta: Int64?
    var edge: Edge?
    var linked: Bool?
    var copyId: UUID?

    var affectsTempo: Bool {
        switch operation {
        case .add: lane == .tempo
        case .edit, .move: item?.lane == .tempo
        case .delete: items?.contains { $0.lane == .tempo } == true
        }
    }
}
