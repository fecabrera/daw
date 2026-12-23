import SwiftUI

struct TrackColorStrip: View {
    static let width: CGFloat = 16
    let color: Color

    var body: some View {
        Rectangle().fill(color).frame(width: Self.width)
            .allowsHitTesting(false).accessibilityHidden(true)
    }
}

enum SoundDeskAppearance: String, CaseIterable {
    case system
    case dark
    case light

    var label: String { rawValue.capitalized }

    var colorScheme: ColorScheme? {
        switch self {
        case .system: nil
        case .dark: .dark
        case .light: .light
        }
    }
}

enum SoundDeskAccent: String, CaseIterable {
    case system, lime, red, deepOrange, amber, green, indigo, deepPurple, pink, blueGrey

    var label: String {
        switch self {
        case .deepOrange: "Deep Orange"
        case .deepPurple: "Deep Purple"
        case .blueGrey: "Blue Grey"
        default: rawValue.capitalized
        }
    }

    static var standard: Self {
        let id = SoundDeskDefaults.shared.accent
        guard let choice = allCases.first(where: { $0.sharedID == id }) else {
            preconditionFailure("Unknown default accent: \(id)")
        }
        return choice
    }

    private var sharedID: String {
        switch self {
        case .lime: "sound_desk_lime"
        case .deepOrange: "deep_orange"
        case .deepPurple: "deep_purple"
        case .blueGrey: "blue_grey"
        default: rawValue
        }
    }

    var color: Color {
        if self == .system { return .controlAccent }
        guard let color = SoundDeskDefaults.shared.accentColors[sharedID] else {
            preconditionFailure("Missing palette color for \(sharedID)")
        }
        return Color(soundDeskRGB: color)
    }
}

enum SoundDeskTheme: String, CaseIterable, Decodable, Sendable {
    case native, dark, light, silver, midnight, graphite

    struct Palette: Equatable {
        let colors: [String: UInt32]

        var background: Color { color("background") ?? .clear }
        var panel: Color { color("panel") ?? .clear }
        var border: Color { color("border") ?? .clear }
        var grid: Color { color("grid") ?? .clear }
        var subdivision: Color { color("grid_subdivision") ?? .clear }

        func color(_ role: String) -> Color? { colors[role].map { Color(soundDeskRGB: $0) } }

        init(colors: [String: UInt32]) { self.colors = colors }

        init(_ background: UInt32, _ panel: UInt32, _ border: UInt32, _ grid: UInt32, _ subdivision: UInt32) {
            colors = ["background": background, "panel": panel, "border": border,
                      "grid": grid, "grid_subdivision": subdivision]
        }
    }

    var label: String { rawValue.capitalized }

    var mode: SoundDeskAppearance? {
        switch self {
        case .native: nil
        case .light, .silver: .light
        case .dark, .midnight, .graphite: .dark
        }
    }

    func levelRail(in scheme: ColorScheme) -> Color {
        // Match the input surface used by egui's stereo meter.
        let rgb: UInt32 = switch self {
        case .native: scheme == .dark ? 0x0f0f0f : 0xeaeaf0
        case .dark: 0x0f0f0f
        case .light: 0xeaeaf0
        case .silver: 0xd8d8d8
        case .midnight: 0x0f1012
        case .graphite: 0x282828
        }
        return Color(soundDeskRGB: rgb)
    }

    var palette: Palette? {
        switch self {
        case .native: nil
        case .dark: Palette(0x121212, 0x1e1e1e, 0x373737, 0x282828, 0x1c1c1c)
        case .light: Palette(0xfbfbfb, 0xffffff, 0xe0e0e0, 0xd0d2d5, 0xdddfe1)
        case .silver: Palette(0xe5e5e5, 0xececec, 0xd8d8d8, 0xd0d0d0, 0xdcdcdc)
        case .midnight: Palette(0x141517, 0x202123, 0x37383a, 0x28292b, 0x1c1d1f)
        case .graphite: Palette(0x292829, 0x323232, 0x494949, 0x474747, 0x3e3e3e)
        }
    }
}

extension EnvironmentValues {
    @Entry var soundDeskThemePalette: SoundDeskTheme.Palette? = nil
}

private extension Color {
    init(soundDeskRGB value: UInt32) {
        self.init(red: Double((value >> 16) & 255) / 255,
                  green: Double((value >> 8) & 255) / 255,
                  blue: Double(value & 255) / 255)
    }
}

extension Color {
#if os(macOS)
    static let controlAccent = Color(nsColor: .controlAccentColor)
    static let controlBackground = Color(nsColor: .controlBackgroundColor)
    static let soundDeskWindowBackground = Color(nsColor: .windowBackgroundColor)
    static let soundDeskTextBackground = Color(nsColor: .textBackgroundColor)
#else
    static let controlAccent = Color.blue
    static let controlBackground = Color(uiColor: .secondarySystemBackground)
    static let soundDeskWindowBackground = Color(uiColor: .systemGroupedBackground)
    static let soundDeskTextBackground = Color(uiColor: .systemBackground)
#endif
}
