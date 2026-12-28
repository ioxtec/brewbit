import Foundation

func text(_ en: String, _ pl: String, _ de: String, _ es: String) -> String {
    switch Bundle.main.preferredLocalizations.first?.prefix(2) {
    case "pl": return pl
    case "de": return de
    case "es": return es
    default: return en
    }
}

struct Day: Codable {
    var updates = 0
    var bytes: UInt64 = 0
    var failed = 0
    // A conservative interaction estimate, independent of download duration.
    var minutes: Double { Double(updates) * 0.5 }
    var space: String { ByteCountFormatter.string(fromByteCount: Int64(clamping: bytes), countStyle: .file) }
    var time: String { "≈ " + minutes.formatted(.number.precision(.fractionLength(0...1))) + " min" }
    static func + (a: Day, b: Day) -> Day {
        Day(updates: a.updates + b.updates, bytes: a.bytes + b.bytes, failed: a.failed + b.failed)
    }
}

struct Bucket: Identifiable {
    let date: Date
    let value: Day
    var id: Date { date }
}

struct Summary: Codable {
    let at: TimeInterval
    let days: [String: Day]

    func series(_ count: Int, at end: Date) -> [Bucket] {
        let calendar = Calendar(identifier: .gregorian)
        let today = calendar.startOfDay(for: end)
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.calendar = calendar
        formatter.dateFormat = "yyyy-MM-dd"
        return (1 - count...0).compactMap { offset in
            guard let date = calendar.date(byAdding: .day, value: offset, to: today) else { return nil }
            return Bucket(date: date, value: days[formatter.string(from: date)] ?? Day())
        }
    }
}

enum Metric: Int, CaseIterable {
    case updates, space, time
    var label: String {
        switch self {
        case .updates: return text("Updates", "Aktualizacje", "Updates", "Actualizaciones")
        case .space: return text("Reclaimed", "Odzyskane miejsce", "Freigegeben", "Espacio liberado")
        case .time: return text("Time saved", "Oszczędzony czas", "Zeit gespart", "Tiempo ahorrado")
        }
    }
    func display(_ day: Day) -> String {
        switch self {
        case .updates: return day.updates.formatted()
        case .space: return day.space
        case .time: return day.time
        }
    }
    func number(_ day: Day) -> Double {
        switch self {
        case .updates: return Double(day.updates)
        case .space: return Double(day.bytes) / 1e6
        case .time: return day.minutes
        }
    }
}
