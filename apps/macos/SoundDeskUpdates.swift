import SwiftUI

@MainActor @Observable
final class SoundDeskUpdates {
    struct Status: Decodable, Equatable {
        let message: String
        let busy: Bool
        let available: Bool
        let ready: Bool
        let can_install: Bool
        let failed: Bool
        let restart_pending: Bool
    }

    enum Command: UInt32 { case poll, check, downloadOnly, openPackage, downloadAndInstall, consumeRestart }

    private final class Handle {
        let pointer = timeline_updates_new()
        deinit { timeline_updates_free(pointer) }
    }

    private let handle = Handle()
    private(set) var status: Status?

    func send(_ command: Command, automatic: Bool = false) {
        guard let value = timeline_updates_command(handle.pointer, command.rawValue, automatic) else { return }
        defer { timeline_audio_free_string(value) }
        if let next = try? JSONDecoder().decode(Status.self, from: Data(String(cString: value).utf8)), status != next {
            status = next
        }
    }

    func install(restart: Bool) -> String? {
        guard let error = timeline_updates_install(handle.pointer, restart) else { return nil }
        defer { timeline_audio_free_string(error) }
        return String(cString: error)
    }
}
