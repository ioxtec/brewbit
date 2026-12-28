import AppIntents
import AppKit

// The Rust controller is the only destination for these read-only commands.
@MainActor private func route(_ selector: String) throws {
    guard NSApp.sendAction(NSSelectorFromString(selector), to: NSApp.delegate, from: NSApp) else {
        throw CocoaError(.featureUnsupported)
    }
}

struct BrewbitSearch: AppIntent {
    static let title: LocalizedStringResource = "Open Brewbit Search"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        try route("quickSearch:")
        return .result()
    }
}
struct BrewbitOverview: AppIntent {
    static let title: LocalizedStringResource = "Show Mac Overview"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        try route("showDashboard:")
        return .result()
    }
}
struct BrewbitCatalog: AppIntent {
    static let title: LocalizedStringResource = "Open App Catalog"
    static let openAppWhenRun = true

    @MainActor func perform() async throws -> some IntentResult {
        try route("browseApps:")
        return .result()
    }
}
struct BrewbitActions: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: BrewbitSearch(), phrases: ["Search in \(.applicationName)"],
            shortTitle: "Quick Search", systemImageName: "magnifyingglass")
        AppShortcut(
            intent: BrewbitOverview(), phrases: ["Show my Mac in \(.applicationName)"],
            shortTitle: "Mac Overview", systemImageName: "chart.bar")
        AppShortcut(
            intent: BrewbitCatalog(), phrases: ["Open the catalog in \(.applicationName)"],
            shortTitle: "App Catalog", systemImageName: "square.grid.2x2")
    }
}
