import SwiftUI
import UniformTypeIdentifiers

@MainActor
@Observable
final class SoundDeskThemeCatalog {
    struct Entry: Decodable, Identifiable, Sendable {
        let id: String
        let name: String
        let base: SoundDeskTheme
        let colors: [String: UInt32]
    }

    private struct Request: Encodable, Sendable {
        let operation: String
        var source: String?
        var id: String?
    }

    private struct Reply: Decodable, Sendable {
        let entries: [Entry]?
        let issues: [String]?
        let imported: String?
        let file: String?
        let error: String?
    }

    let folder = URL.applicationSupportDirectory.appending(path: "DAW/themes", directoryHint: .isDirectory)
    private(set) var entries: [Entry] = []
    private(set) var issues: [String] = []
    private(set) var busy = false
    var error: String?

    func entry(_ id: String) -> Entry? { entries.first { $0.id == id } }

    func refresh() async { _ = await update(.init(operation: "scan")) }

    func importFile(_ url: URL) async -> String? {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        return await update(.init(operation: "import", source: url.path))?.imported
    }

    func edit(_ id: String) async {
        if let file = await update(.init(operation: "edit", id: id))?.file {
#if os(macOS)
            if !NSWorkspace.shared.open(URL(filePath: file)) { error = "Could not open the theme file." }
#else
            await UIApplication.shared.open(URL(filePath: file))
#endif
        }
    }

    func openFolder() async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        let folder = folder
        do {
            try await Task.detached(priority: .userInitiated) {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            }.value
#if os(macOS)
            error = NSWorkspace.shared.open(folder) ? nil : "Could not open the Themes folder."
#else
            await UIApplication.shared.open(folder)
#endif
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func update(_ request: Request) async -> Reply? {
        guard !busy else { return nil }
        busy = true
        defer { busy = false }
        let directory = folder.path
        let reply = await Task.detached(priority: .userInitiated) {
            guard let data = try? JSONEncoder().encode(request),
                  let raw = directory.withCString({ directory in
                      String(decoding: data, as: UTF8.self).withCString { timeline_themes(directory, $0) }
                  }) else { return nil as Reply? }
            defer { timeline_audio_free_string(raw) }
            return try? JSONDecoder().decode(Reply.self, from: Data(bytes: raw, count: strlen(raw)))
        }.value
        error = reply == nil ? "Could not read the theme catalog." : reply?.error
        if let entries = reply?.entries, let issues = reply?.issues {
            self.entries = entries
            self.issues = issues
        }
        return reply
    }
}

struct ThemeSettings: View {
    @Binding var selection: String
    let catalog: SoundDeskThemeCatalog
    let fallback: String
    @State private var importing = false

    private var picker: some View {
        LabeledContent("Theme") {
            HStack(spacing: 8) {
                Picker("Theme", selection: $selection) {
                    Text(SoundDeskTheme.native.label).tag(SoundDeskTheme.native.rawValue)
                    ForEach(SoundDeskTheme.allCases.dropFirst(), id: \.self) { theme in
                        Text(theme.label).tag(theme.rawValue)
                    }
                    ForEach(catalog.entries.filter { SoundDeskTheme(rawValue: $0.id) == nil }) { entry in
                        Text(label(for: entry)).tag(entry.id)
                    }
                    if unavailable { Text(selection).tag(selection) }
                }
                .labelsHidden()
                .accessibilityLabel("Theme")
                icon("Refresh Themes", "arrow.clockwise") { Task { await catalog.refresh() } }
            }
        }
        .tint(.primary)
    }

    var body: some View {
        Section {
            picker
            HStack {
                Text("Themes folder")
                    .fixedSize(horizontal: true, vertical: false)
                Text(catalog.folder.path)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .trailing)
                    .layoutPriority(-1)
                    .help(catalog.folder.path)
                    .accessibilityLabel("Themes folder path")
                    .accessibilityValue(catalog.folder.path)
                HStack {
                    folderButton("Copy Themes Folder Path", "document.on.document") {
#if os(macOS)
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(catalog.folder.path, forType: .string)
#else
                        UIPasteboard.general.string = catalog.folder.path
#endif
                    }
                    folderButton("Open Themes Folder", "folder") { Task { await catalog.openFolder() } }
                }
                .fixedSize(horizontal: true, vertical: false)
            }
            HStack {
                Button("Import…") { importing = true }
                Button("Edit Theme File") { Task { await catalog.edit(selection) } }
                    .disabled(selection == SoundDeskTheme.native.rawValue || unavailable)
                if catalog.busy { ProgressView().controlSize(.small) }
            }
            if unavailable {
                Text("Theme \(selection) is unavailable. Using \(fallback).")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if let error = catalog.error {
                Text(error).foregroundStyle(.red).textSelection(.enabled)
            }
            if !catalog.issues.isEmpty {
                DisclosureGroup("Theme file issues") {
                    ForEach(Array(catalog.issues.enumerated()), id: \.offset) { _, issue in
                        Text(issue).font(.callout).textSelection(.enabled)
                    }
                }
            }
        }
        .tint(.primary)
        .fileImporter(isPresented: $importing, allowedContentTypes: [.json]) { result in
            switch result {
            case .success(let url):
                Task { if let id = await catalog.importFile(url) { selection = id } }
            case .failure(let error):
                catalog.error = error.localizedDescription
            }
        }
        .disabled(catalog.busy)
    }

    private var unavailable: Bool {
        SoundDeskTheme(rawValue: selection) == nil && catalog.entry(selection) == nil
    }

    private func label(for entry: SoundDeskThemeCatalog.Entry) -> String {
        let duplicate = catalog.entries.contains {
            $0.id != entry.id && $0.name.caseInsensitiveCompare(entry.name) == .orderedSame
        }
        return duplicate ? "\(entry.name) (\(entry.id))" : entry.name
    }

    private func icon(_ label: String, _ symbol: String, action: @escaping () -> Void) -> some View {
        Button(label, systemImage: symbol, action: action).labelStyle(.iconOnly)
            .help(label).disabled(catalog.busy)
    }

    private func folderButton(_ label: String, _ symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 12, weight: .medium))
                .frame(width: 28, height: 24)
        }
        .buttonStyle(SoundDeskControlStyle())
        .accessibilityLabel(label)
        .help(label)
        .disabled(catalog.busy)
    }
}
