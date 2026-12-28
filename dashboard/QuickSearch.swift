import AppKit
import Carbon.HIToolbox
import SwiftUI

extension View {
    @ViewBuilder func quickSurface() -> some View {
        #if compiler(>=6.2)
            if #available(macOS 26, *) {
                glassEffect(.regular.interactive(), in: Capsule())
            } else {
                background(.regularMaterial, in: Capsule())
            }
        #else
            background(.regularMaterial, in: Capsule())
        #endif
    }
}

@MainActor
func sendCommand(_ selector: String, query: String = "") {
    NSApp.sendAction(NSSelectorFromString(selector), to: NSApp.delegate, from: query as NSString)
}

struct SearchItem: Identifiable {
    enum Target {
        case action(String)
        case application(URL)
        case catalog(String)
    }
    let title: String
    let icon: String
    let target: Target
    var id: String {
        switch target {
        case .action(let selector): return selector
        case .application(let url): return url.path
        case .catalog: return "catalog-query"
        }
    }

    static let commands: [SearchItem] = [
        .init(
            title: text("Mac overview", "Przegląd Maca", "Mac-Übersicht", "Panel del Mac"), icon: "chart.bar",
            target: .action("showDashboard:")),
        .init(
            title: text("App catalog", "Katalog aplikacji", "App-Katalog", "Catálogo de apps"),
            icon: "square.grid.2x2", target: .action("browseApps:")),
        .init(
            title: text(
                "History and statistics", "Historia i statystyki", "Verlauf und Statistik",
                "Historial y estadísticas"), icon: "clock", target: .action("showActivity:")),
        .init(
            title: text("Settings", "Ustawienia", "Einstellungen", "Ajustes"), icon: "gearshape",
            target: .action("openSettings:")),
        .init(
            title: text("Activity log", "Dziennik", "Protokoll", "Registro"), icon: "doc.text",
            target: .action("openLog:")),
    ]

    static func applications() -> [SearchItem] {
        let fm = FileManager.default
        let paths = [
            URL(fileURLWithPath: "/Applications"),
            fm.homeDirectoryForCurrentUser.appendingPathComponent("Applications"),
            URL(fileURLWithPath: "/System/Applications"),
            URL(fileURLWithPath: "/System/Applications/Utilities"),
        ]
        var items: [SearchItem] = []
        for dir in paths {
            let urls =
                (try? fm.contentsOfDirectory(
                    at: dir, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
                    options: .skipsHiddenFiles)) ?? []
            for url in urls where url.pathExtension == "app" {
                guard let info = try? url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
                    info.isDirectory == true, info.isSymbolicLink == false
                else { continue }
                let name = url.deletingPathExtension().lastPathComponent
                if name.caseInsensitiveCompare("Brewbit") != .orderedSame {
                    items.append(SearchItem(title: name, icon: "app", target: .application(url)))
                }
            }
        }
        return items.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
    }

    static func results(_ raw: String, apps: [SearchItem]) -> [SearchItem] {
        let query = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if query.isEmpty { return commands }
        let matches = (commands + apps).filter { $0.title.localizedStandardContains(query) }
        let sorted = matches.sorted { a, b in
            let prefix: (SearchItem) -> Bool = {
                $0.title.range(of: query, options: [.anchored, .caseInsensitive, .diacriticInsensitive]) != nil
            }
            return prefix(a) && !prefix(b)
        }
        let label = text("Search Homebrew", "Szukaj w Homebrew", "In Homebrew suchen", "Buscar en Homebrew")
        return sorted + [SearchItem(title: "\(label) · \(query)", icon: "shippingbox", target: .catalog(query))]
    }
}

@MainActor
final class SearchModel: ObservableObject {
    @Published var query = "" { didSet { filter() } }
    @Published var selected = 0
    @Published var rows = SearchItem.commands
    @Published var enabled = !UserDefaults.standard.bool(forKey: "QuickSearchDisabled")
    @Published var conflict = false
    var apps: [SearchItem] = [] { didSet { filter() } }
    private func filter() {
        selected = 0
        rows = SearchItem.results(query, apps: apps)
    }
    func run(_ item: SearchItem) {
        searchPanel?.orderOut(nil)
        switch item.target {
        case .application(let url):
            if !NSWorkspace.shared.open(url) { NSSound.beep() }
        case .action(let selector): sendCommand(selector)
        case .catalog(let query): sendCommand("catalogQuery:", query: query)
        }
    }
}

@MainActor private var searchPanel: SearchPanel?
@MainActor private let model = SearchModel()
@MainActor private var hotKey: EventHotKeyRef?
@MainActor private var handler: EventHandlerRef?
private let signature: OSType = 0x4272_6274

@MainActor private func configureHotKey() {
    if let key = hotKey {
        UnregisterEventHotKey(key)
        hotKey = nil
    }
    model.conflict = false
    guard model.enabled else { return }
    if handler == nil {
        var spec = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(
            GetApplicationEventTarget(),
            { _, event, _ in
                guard let event else { return OSStatus(eventNotHandledErr) }
                var id = EventHotKeyID()
                let status = GetEventParameter(
                    event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil,
                    MemoryLayout<EventHotKeyID>.size, nil, &id)
                guard status == noErr, id.signature == signature, id.id == 1 else {
                    return OSStatus(eventNotHandledErr)
                }
                DispatchQueue.main.async { sendCommand("quickSearch:") }
                return noErr
            }, 1, &spec, nil, &handler)
    }
    guard handler != nil else {
        model.conflict = true
        return
    }
    let code = RegisterEventHotKey(
        UInt32(kVK_ANSI_B), UInt32(cmdKey | optionKey), EventHotKeyID(signature: signature, id: 1),
        GetApplicationEventTarget(), 0, &hotKey)
    model.conflict = code != noErr
}

private final class SearchPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override func resignKey() {
        super.resignKey()
        orderOut(nil)
    }
    override func sendEvent(_ event: NSEvent) {
        if event.type == .keyDown && event.modifierFlags.intersection([.command, .control, .option]).isEmpty {
            switch Int(event.keyCode) {
            case kVK_Escape:
                orderOut(nil)
                return
            case kVK_UpArrow:
                model.selected = max(0, model.selected - 1)
                return
            case kVK_DownArrow:
                model.selected = min(model.rows.count - 1, model.selected + 1)
                return
            case kVK_Return, kVK_ANSI_KeypadEnter:
                if model.rows.indices.contains(model.selected) { model.run(model.rows[model.selected]) }
                return
            default: break
            }
        }
        super.sendEvent(event)
    }
}

struct Palette: View {
    @ObservedObject var state: SearchModel
    @FocusState private var focused: Bool
    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField(
                    text(
                        "Find apps or actions", "Szukaj aplikacji lub akcji", "Apps oder Aktionen suchen",
                        "Buscar apps o acciones"), text: $state.query
                )
                .focused($focused).textFieldStyle(.plain)
            }.font(.title2).padding(18)
            Divider()
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(spacing: 2) {
                        ForEach(Array(state.rows.enumerated()), id: \.element.id) { i, item in
                            Button {
                                state.run(item)
                            } label: {
                                HStack(spacing: 12) {
                                    if case .application(let url) = item.target {
                                        Image(nsImage: NSWorkspace.shared.icon(forFile: url.path)).resizable()
                                            .frame(width: 24, height: 24)
                                    } else {
                                        Image(systemName: item.icon).frame(width: 24).foregroundStyle(
                                            Color.accentColor)
                                    }
                                    Text(item.title).lineLimit(1)
                                    Spacer()
                                    if i == state.selected {
                                        Image(systemName: "return").foregroundStyle(.secondary)
                                    }
                                }.padding(.horizontal, 12).frame(height: 38).contentShape(Rectangle())
                                    .background(
                                        i == state.selected ? Color.accentColor.opacity(0.18) : .clear,
                                        in: RoundedRectangle(cornerRadius: 9))
                            }.buttonStyle(.plain).id(i).help(item.id.hasPrefix("/") ? item.id : item.title)
                        }
                    }.padding(8)
                }.onChange(of: state.selected) { _, index in proxy.scrollTo(index) }
            }.frame(height: 216)
            Divider()
            HStack {
                Toggle("⌥⌘B", isOn: $state.enabled).toggleStyle(.switch).controlSize(.small)
                    .onChange(of: state.enabled) { _, on in
                        UserDefaults.standard.set(!on, forKey: "QuickSearchDisabled")
                        configureHotKey()
                    }
                if state.conflict {
                    Text(text("Shortcut in use", "Skrót zajęty", "Kürzel belegt", "Atajo ocupado"))
                        .foregroundStyle(.orange)
                }
                Spacer()
                Text(
                    text(
                        "↑↓ Choose   ↵ Open   esc Close", "↑↓ Wybierz   ↵ Otwórz   esc Zamknij",
                        "↑↓ Wählen   ↵ Öffnen   esc Schließen", "↑↓ Elegir   ↵ Abrir   esc Cerrar")
                ).foregroundStyle(.secondary)
            }.font(.caption).padding(.horizontal, 16).frame(height: 39)
        }.frame(width: 540).background(.regularMaterial, in: RoundedRectangle(cornerRadius: 20))
            .onAppear { focused = true }
    }
}

@MainActor @_cdecl("BrewbitSearchControl")
public func control(_ show: Bool) -> Bool {
    if CommandLine.arguments.contains("--verify-ui") {
        return NSHostingView(rootView: Palette(state: model)).fittingSize.width >= 530
    }
    if !show {
        configureHotKey()
        return true
    }
    if let panel = searchPanel, panel.isVisible {
        panel.orderOut(nil)
        return true
    }
    let panel =
        searchPanel
        ?? SearchPanel(contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: false)
    panel.isReleasedWhenClosed = false
    panel.isOpaque = false
    panel.backgroundColor = .clear
    panel.hasShadow = true
    panel.level = .floating
    panel.collectionBehavior = [.moveToActiveSpace, .fullScreenAuxiliary]
    model.query = ""
    let view = NSHostingView(rootView: Palette(state: model))
    panel.contentView = view
    panel.setContentSize(view.fittingSize)
    panel.center()
    searchPanel = panel
    NSApp.activate()
    panel.makeKeyAndOrderFront(nil)
    Task.detached {
        let apps = SearchItem.applications()
        await MainActor.run { model.apps = apps }
    }
    return true
}
