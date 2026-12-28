import AppKit
import Charts
import SwiftUI

struct Change: Decodable {
    let at: TimeInterval
    let name, version: String
}
struct Report: Decodable {
    let summary: Summary
    let guards, agents: [String]
    let changes: [Change]
    let login: Bool
}

extension Metric {
    var color: Color { [Color.blue, .teal, .orange][rawValue] }
    var icon: String { ["arrow.triangle.2.circlepath", "internaldrive", "clock"][rawValue] }
}

struct Dashboard: View {
    let report: Report
    private let month: [Bucket]
    private let freeSpace: String?

    init(report: Report) {
        self.report = report
        month = report.summary.series(30, at: Date(timeIntervalSince1970: report.summary.at))
        let home = FileManager.default.homeDirectoryForCurrentUser
        let capacity = try? home.resourceValues(forKeys: [.volumeAvailableCapacityKey])
        freeSpace = capacity?.volumeAvailableCapacity.map {
            ByteCountFormatter.string(fromByteCount: Int64($0), countStyle: .file)
        }
    }
    @State private var range = 7
    @State private var metric = Metric.updates
    @State private var selectedDate: Date?
    @State private var filter = ""
    @State private var showAgents = false
    private var title: String { text("Mac overview", "Przegląd Maca", "Mac-Übersicht", "Panel del Mac") }

    var body: some View {
        let days = Array(month.suffix(range))
        let total = days.map(\.value).reduce(Day(), +)
        let changes = report.changes.filter {
            $0.at >= (days.first?.date.timeIntervalSince1970 ?? 0)
                && (filter.isEmpty || $0.name.localizedStandardContains(filter)
                    || $0.version.localizedStandardContains(filter))
        }
        VStack(spacing: 16) {
            HStack {
                VStack(alignment: .leading, spacing: 4) {
                    Text(title).font(.title.bold())
                    Text(
                        Date(timeIntervalSince1970: report.summary.at),
                        format: .dateTime.weekday(.wide).day().month(.wide).hour().minute()
                    )
                    .font(.subheadline).foregroundStyle(.secondary)
                }
                Spacer()
                Button {
                    sendCommand("quickSearch:")
                } label: {
                    Label(text("Search", "Szukaj", "Suchen", "Buscar"), systemImage: "magnifyingglass")
                }.buttonStyle(.borderless).padding(.horizontal, 12).frame(height: 30).quickSurface()
                Picker("", selection: $range) {
                    Text(text("7 days", "7 dni", "7 Tage", "7 días")).tag(7)
                    Text(text("30 days", "30 dni", "30 Tage", "30 días")).tag(30)
                }.labelsHidden().pickerStyle(.segmented).frame(width: 174)
            }
            HStack(spacing: 12) {
                ForEach(Metric.allCases, id: \.self) { m in
                    Button {
                        metric = m
                    } label: {
                        VStack(alignment: .leading, spacing: 7) {
                            Label(m.label, systemImage: m.icon).foregroundStyle(m.color).font(.headline)
                            Text(m.display(total)).font(.title.bold().monospacedDigit()).minimumScaleFactor(
                                0.65
                            ).lineLimit(1)
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(14)
                            .background(
                                m.color.opacity(metric == m ? 0.15 : 0.04),
                                in: RoundedRectangle(cornerRadius: 13)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 13).stroke(
                                    m.color.opacity(metric == m ? 0.8 : 0.15))
                            )
                            .contentShape(Rectangle())
                    }.buttonStyle(.plain)
                }
            }
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(metric.label + ["", " · MB", " · min"][metric.rawValue]).bold()
                    Spacer()
                    if let date = selectedDate,
                        let d = days.first(where: { Calendar.current.isDate($0.date, inSameDayAs: date) })
                    {
                        Text(d.date, format: .dateTime.day().month())
                        Text(metric.display(d.value)).bold()
                    } else {
                        Text(
                            text("Failed actions", "Nieudane operacje", "Fehlgeschlagen", "Errores") + " · "
                                + String(total.failed)
                        )
                        .foregroundStyle(total.failed == 0 ? Color.secondary : .orange)
                    }
                }
                Chart(days) { d in
                    BarMark(
                        x: .value("Date", d.date, unit: .day), y: .value(metric.label, metric.number(d.value))
                    )
                    .foregroundStyle(metric.color.gradient).cornerRadius(4)
                }
                .chartXSelection(value: $selectedDate)
                .chartXAxis {
                    AxisMarks(values: .stride(by: .day, count: range == 7 ? 1 : 5)) {
                        AxisValueLabel(format: .dateTime.day().month(.twoDigits), centered: true)
                    }
                }
                .chartYScale(domain: 0...max(1, days.map { metric.number($0.value) }.max() ?? 0))
                .frame(height: 116)
                Text(
                    text(
                        "Estimate: 30 seconds per successful update.",
                        "Szacunek czasu zakłada 30 sekund na udaną aktualizację.",
                        "Schätzung mit 30 Sekunden pro erfolgreichem Update.",
                        "Estimación de 30 segundos por actualización correcta.")
                )
                .font(.caption).foregroundStyle(.secondary)
            }.card()
            HStack(alignment: .top, spacing: 14) {
                VStack(alignment: .leading, spacing: 8) {
                    Label(
                        text("Mac health", "Stan Maca", "Mac-Status", "Estado del Mac"), systemImage: "shield"
                    ).font(.headline)
                    ForEach(report.guards, id: \.self) { Text($0) }
                    if let space = freeSpace {
                        Label(
                            text("Free", "Wolne", "Frei", "Libre") + " · " + space, systemImage: "internaldrive"
                        )
                    }
                    Divider()
                    Text(text("Login items", "Autostart", "Anmeldeobjekte", "Inicio de sesión")).font(.headline)
                    Text(
                        "Brewbit · "
                            + (report.login
                                ? text("On", "Włączony", "Ein", "Activado")
                                : text("Off", "Wyłączony", "Aus", "Desactivado")))
                    Button {
                        showAgents.toggle()
                    } label: {
                        Text(
                            text("Agent files", "Pliki agentów", "Agentendateien", "Archivos de agentes")
                                + " · " + String(report.agents.count))
                    }.popover(isPresented: $showAgents) {
                        VStack(alignment: .leading) {
                            Text(
                                text(
                                    "Installed agents may be inactive.",
                                    "Zainstalowani agenci mogą być nieaktywni.",
                                    "Installierte Agenten können inaktiv sein.",
                                    "Los agentes instalados pueden estar inactivos.")
                            ).bold()
                            List(report.agents, id: \.self) { Text($0).textSelection(.enabled) }
                        }.padding().frame(width: 380, height: 270)
                    }
                    Button(
                        text(
                            "Open login settings ↗", "Ustawienia logowania ↗", "Anmeldeoptionen ↗",
                            "Ajustes de inicio ↗")
                    ) {
                        if let url = URL(
                            string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
                        {
                            NSWorkspace.shared.open(url)
                        }
                    }.buttonStyle(.link)
                }.frame(width: 224, alignment: .leading).frame(maxHeight: .infinity, alignment: .top).card()
                VStack(alignment: .leading) {
                    HStack {
                        Label(
                            text("Version changes", "Zmiany wersji", "Versionsverlauf", "Cambios de versión"),
                            systemImage: "clock.arrow.circlepath"
                        ).font(.headline)
                        Spacer()
                        TextField(
                            text("App or version", "Aplikacja lub wersja", "App oder Version", "App o versión"),
                            text: $filter
                        )
                        .textFieldStyle(.roundedBorder).frame(width: 164)
                    }
                    if changes.isEmpty {
                        Text(
                            text(
                                "No changes in this period.", "Brak zmian w tym okresie.", "Keine Änderungen.",
                                "Sin cambios.")
                        ).foregroundStyle(.secondary)
                    }
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 7) {
                            ForEach(changes.indices, id: \.self) { i in
                                let c = changes[i]
                                HStack {
                                    Text(c.name).fontWeight(.semibold).lineLimit(1).help(c.name)
                                    Spacer()
                                    Text(
                                        Date(timeIntervalSince1970: c.at),
                                        format: .dateTime.day().month().hour().minute()
                                    ).foregroundStyle(.secondary).font(.caption)
                                }
                                Text(c.version).font(.callout.monospacedDigit()).textSelection(.enabled)
                                Divider()
                            }
                        }
                    }
                }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).card()
            }
        }.padding(20).frame(minWidth: 720, minHeight: 680)
    }
}

extension View {
    fileprivate func card() -> some View {
        padding(15).background(.quaternary.opacity(0.38), in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).stroke(.separator.opacity(0.55)))
    }
}

@MainActor private var window: NSWindow?
@MainActor @_cdecl("BrewbitShowDashboard")
public func present(_ raw: UnsafePointer<CChar>) -> Bool {
    guard let report = try? JSONDecoder().decode(Report.self, from: Data(String(cString: raw).utf8)) else {
        return false
    }
    let view = NSHostingView(rootView: Dashboard(report: report))
    let panel =
        window
        ?? NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 780, height: 700),
            styleMask: [.titled, .resizable, .closable, .miniaturizable], backing: .buffered, defer: false)
    panel.title = "Brewbit"
    panel.isReleasedWhenClosed = false
    panel.contentView = view
    if CommandLine.arguments.contains("--verify-ui") {
        panel.layoutIfNeeded()
        return view.bounds.width > 0 && view.bounds.height > 0
    }
    if window == nil { panel.center() }
    window = panel
    NSApp.activate()
    panel.makeKeyAndOrderFront(nil)
    return true
}
