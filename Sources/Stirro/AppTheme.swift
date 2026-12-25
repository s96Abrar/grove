import SwiftUI
import AppKit

enum StirroColor {
    private static func hex(_ v: UInt32) -> NSColor {
        NSColor(srgbRed: CGFloat((v >> 16) & 0xFF) / 255, green: CGFloat((v >> 8) & 0xFF) / 255, blue: CGFloat(v & 0xFF) / 255, alpha: 1)
    }
    private static func pair(_ dark: UInt32, _ light: UInt32) -> Color {
        Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? hex(dark) : hex(light) })
    }
    static let surface              = pair(0x0E110F, 0xF7F8F6)
    static let surfaceContainer     = pair(0x161817, 0xECEEEB)
    static let surfaceHigh          = pair(0x1D201E, 0xE2E4E0)
    static let surfaceHighest       = pair(0x262A27, 0xD6D9D4)
    static let onSurface            = pair(0xF1F1EF, 0x161817)
    static let onSurfaceVariant     = pair(0xA7ABA8, 0x5A6052)
    static let outline              = pair(0x3A3E3B, 0x8D9383)
    static let outlineVariant       = pair(0x232624, 0xD5D8D3)
    static let primary              = pair(0xADE082, 0x3E691A)
    static let onPrimary            = pair(0x0C2000, 0xFFFFFF)
    static let primaryContainer     = pair(0x1E3310, 0xD0FFA6)
    static let onPrimaryContainer   = pair(0xD0FFA6, 0x0C2000)
    static let attention            = pair(0xF5A524, 0xB86E00)
    static let attentionContainer   = pair(0x3B2400, 0xFFF1DC)
    static let onAttentionContainer = pair(0xFFDDB5, 0x3B2400)
    static let error                = pair(0xE05A5A, 0xC23B3B)
    static let onError              = pair(0x1A0203, 0xFFFFFF)
    static let errorContainer       = pair(0x3B1214, 0xFDE7E6)
    static let onErrorContainer     = pair(0xFFB3B0, 0x3B1214)
    static let success              = pair(0x4CC37A, 0x2E8B57)
    static let successContainer     = pair(0x0D2B18, 0xDDF5E5)
    static let onSuccessContainer   = pair(0x84FAAB, 0x0D2B18)
    static let diffAdd              = pair(0x112418, 0xE6F6EA)
    static let onDiffAdd            = pair(0x84FAAB, 0x0D2B18)
    static let diffDel              = pair(0x291315, 0xFCE8E7)
    static let onDiffDel            = pair(0xFFB3B0, 0x3B1214)
}
enum StirroRadius { static let xs: CGFloat = 4, sm: CGFloat = 6, md: CGFloat = 8, lg: CGFloat = 10 }
enum StirroMetrics { static let sidebarWidth: CGFloat = 256, headerHeight: CGFloat = 44, tabBarHeight: CGFloat = 36 }
extension Font {
    static let stirroHeadlineMd = Font.system(size: 16, weight: .semibold)
    static let stirroTitleSm    = Font.system(size: 13, weight: .semibold)
    static let stirroBodyMd     = Font.system(size: 13)
    static let stirroBodySm     = Font.system(size: 12)
    static let stirroLabelMd    = Font.system(size: 12, weight: .medium)
    static let stirroLabelSm    = Font.system(size: 11, weight: .medium)
    static let stirroMonoMd     = Font.system(size: 12.5, design: .monospaced)
    static let stirroMonoSm     = Font.system(size: 11.5, design: .monospaced)
}

struct AppTheme {
    let sidebarBackground: Color
    let panelBackground: Color
    let mainBackground: Color
    let accent: Color
    let terminalBackground: NSColor
    /// Ultra-thin vibrancy in the HighPerformance tier; nil → opaque surfaces.
    let material: Material?
    let animationsEnabled: Bool
    /// Show terminal cursors without blinking (Efficient profile, Reduce Motion).
    let steadyCursor: Bool

    static func resolved(tier: PerformanceTier, animationsEnabled: Bool,
                         scheme: ColorScheme, reduceTransparency: Bool, reduceMotion: Bool) -> AppTheme {
        let dark = scheme == .dark
        let allowMaterial = tier == .highPerformance && !reduceTransparency && !reduceMotion
        return AppTheme(
            sidebarBackground: StirroColor.surfaceContainer,
            panelBackground: StirroColor.surfaceContainer,
            mainBackground: StirroColor.surface,
            accent: StirroColor.primary,
            terminalBackground: dark ? NSColor(calibratedRed: 0.055, green: 0.065, blue: 0.06, alpha: 1) : .textBackgroundColor,
            material: allowMaterial ? .ultraThinMaterial : nil,
            animationsEnabled: animationsEnabled && !reduceMotion && !reduceTransparency,
            steadyCursor: tier == .efficient || reduceMotion)
    }

    static let `default` = AppTheme(
        sidebarBackground: StirroColor.surfaceContainer,
        panelBackground: StirroColor.surfaceContainer,
        mainBackground: StirroColor.surface,
        accent: StirroColor.primary,
        terminalBackground: NSColor(calibratedRed: 0.055, green: 0.065, blue: 0.06, alpha: 1),
        material: nil,
        animationsEnabled: false,
        steadyCursor: false)
}

private struct AppThemeKey: EnvironmentKey {
    static let defaultValue = AppTheme.default
}

extension EnvironmentValues {
    var appTheme: AppTheme {
        get { self[AppThemeKey.self] }
        set { self[AppThemeKey.self] = newValue }
    }
}

/// Runs `body` with a spring animation only when the active profile tier
/// allows it (HighPerformance and accessibility preferences permitting).
func withProfileAnimation<T>(_ body: () throws -> T) rethrows -> T {
    let enabled = MainActor.assumeIsolated { PerformanceProfileManager.shared.animationsEnabled }
    if enabled {
        return try withAnimation(.spring(response: 0.22, dampingFraction: 0.88), body)
    }
    return try withTransaction(Transaction(animation: nil), body)
}
