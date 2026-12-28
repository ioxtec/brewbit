import Foundation

@main
struct DashboardTests {
    static func main() throws {
        let data = Data("""
        {"at":1700000000,"days":{
            "2026-03-08":{"updates":5,"bytes":4096,"failed":1},
            "2026-03-01":{"updates":3,"bytes":512,"failed":0}
        }}
        """.utf8)
        let snapshot = try JSONDecoder().decode(Summary.self, from: data)
        let calendar = Calendar(identifier: .gregorian)
        let end = calendar.date(from: DateComponents(year: 2026, month: 3, day: 9, hour: 10))!
        let week = snapshot.series(7, at: end)
        let month = snapshot.series(30, at: end)
        precondition(week.count == 7 && month.count == 30)
        precondition(week.last?.value.updates == 0)
        let total = week.map(\.value).reduce(Day(), +)
        precondition(total.updates == 5 && total.failed == 1 && total.bytes == 4096)
        precondition(total.minutes == 2.5)
        precondition(month.map(\.value).reduce(Day(), +).updates == 8)
        print("Dashboard and widget date ranges verified")
    }
}
