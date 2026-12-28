import AppKit
import AppIntents

@MainActor
private final class Receiver: NSObject, NSApplicationDelegate {
    var received = [String]()
    @objc func quickSearch(_ sender: Any) { received.append("search") }
    @objc func showDashboard(_ sender: Any) { received.append("overview") }
    @objc func browseApps(_ sender: Any) { received.append("catalog") }
    @objc func catalogQuery(_ sender: NSString) { received.append(sender as String) }
}

@main
struct SearchTests {
    @MainActor static func main() async throws {
        let app = NSApplication.shared
        let receiver = Receiver()
        app.delegate = receiver
        _ = try await BrewbitSearch().perform()
        _ = try await BrewbitOverview().perform()
        _ = try await BrewbitCatalog().perform()
        precondition(receiver.received == ["search","overview","catalog"])
        let state = SearchModel()
        state.apps = ["My Editor", "Editor"].map {
            SearchItem(title:$0,icon:"app",target:.application(URL(fileURLWithPath:"/Applications/\($0).app")))
        }
        state.query = " edi "
        precondition(state.rows.first?.title == "Editor")
        precondition(state.rows.count == 3)
        state.selected = 2
        state.query = "no-local-match"
        precondition(state.selected == 0 && state.rows.count == 1)
        state.run(state.rows[0])
        precondition(receiver.received.last == "no-local-match")
        state.query = " "
        precondition(state.rows.count == SearchItem.commands.count)
        print("Verified three App Intents, ranking, selection and catalog handoff")
    }
}
