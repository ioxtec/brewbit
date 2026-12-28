import SwiftUI
import WidgetKit

struct Entry: TimelineEntry {
    let date: Date
    let summary: Summary?
}

struct Provider: TimelineProvider {
    func placeholder(in context: Context) -> Entry { Entry(date: Date(), summary: nil) }
    func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) { completion(load()) }
    func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
        let entry = load()
        completion(Timeline(entries: [entry], policy: .after(entry.date.addingTimeInterval(1800))))
    }
    private func load() -> Entry {
        let empty = Entry(date: Date(), summary: nil)
        guard let group = Bundle.main.object(forInfoDictionaryKey: "BrewbitWidgetGroup") as? String,
            let root = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group),
            let data = try? Data(contentsOf: root.appendingPathComponent("summary.json")),
            let summary = try? JSONDecoder().decode(Summary.self, from: data)
        else { return empty }
        return Entry(date: Date(), summary: summary)
    }
}

struct WidgetView: View {
    let entry: Entry
    @Environment(\.widgetFamily) private var family
    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack {
                Label("Brewbit", systemImage: "cup.and.saucer.fill").font(.headline).foregroundStyle(.indigo)
                Spacer()
                if family == .systemMedium, let summary = entry.summary {
                    Text(Date(timeIntervalSince1970: summary.at), style: .relative).font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            if let summary = entry.summary {
                let series = summary.series(7, at: entry.date)
                let total = series.map(\.value).reduce(Day(), +)
                HStack(spacing: 10) {
                    ForEach(Metric.allCases, id: \.self) { metric in
                        if metric == .updates || family == .systemMedium {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(metric.display(total)).font(.title2.bold()).minimumScaleFactor(0.55)
                                    .lineLimit(1)
                                Text(metric.label).font(.caption).lineLimit(1).minimumScaleFactor(0.7)
                            }.frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
                let maximum = max(1, series.map { $0.value.updates }.max() ?? 1)
                HStack(alignment: .bottom, spacing: 4) {
                    ForEach(series) { bucket in
                        Capsule().fill(bucket.value.updates > 0 ? Color.indigo : Color.secondary.opacity(0.25))
                            .frame(height: 3 + CGFloat(bucket.value.updates) / CGFloat(maximum) * 18)
                            .accessibilityLabel(Text(bucket.date, style: .date))
                            .accessibilityValue(String(bucket.value.updates))
                    }
                }.frame(height: 21, alignment: .bottom)
                Text(text("Last 7 days", "Ostatnie 7 dni", "Letzte 7 Tage", "Últimos 7 días")).font(.caption2)
                    .foregroundStyle(.secondary)
            } else {
                Text(
                    text(
                        "Open Brewbit to load activity.", "Otwórz Brewbit, aby wczytać dane.",
                        "Brewbit zum Laden öffnen.", "Abre Brewbit para cargar datos.")
                ).font(.callout)
            }
        }.containerBackground(.background, for: .widget)
    }
}

@main
struct BrewbitWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "BrewbitActivity", provider: Provider()) { WidgetView(entry: $0) }
            .configurationDisplayName("Brewbit")
            .description(
                Text(text("Weekly activity", "Aktywność tygodniowa", "Wochenübersicht", "Actividad semanal"))
            )
            .supportedFamilies([.systemSmall, .systemMedium])
    }
}
