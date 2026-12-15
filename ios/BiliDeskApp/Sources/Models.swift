import SwiftUI
import Foundation

// JSON models mirroring bilidesk-core serde structs (snake_case on the wire,
// decoded with .convertFromSnakeCase).

struct SearchItem: Codable, Identifiable, Hashable {
    let bvid: String
    let title: String
    let author: String
    let mid: Int64
    let play: Int64
    let duration: String
    let cover: String
    let description: String
    var id: String { bvid }
}

struct VideoOwner: Codable, Hashable {
    let mid: Int64
    let name: String
    let face: String
}

struct VideoStat: Codable, Hashable {
    let view: Int64
    let danmaku: Int64
    let reply: Int64
    let favorite: Int64
    let coin: Int64
    let share: Int64
    let like: Int64
}

struct VideoPage: Codable, Hashable, Identifiable {
    let cid: Int64
    let page: Int32
    let part: String
    let duration: Int64
    var id: Int64 { cid }
}

struct VideoInfo: Codable, Hashable {
    let bvid: String
    let aid: Int64
    let cid: Int64
    let title: String
    let desc: String
    let pic: String
    let duration: Int64
    let pubdate: Int64
    let owner: VideoOwner
    let stat: VideoStat
    let pages: [VideoPage]
}

struct PlayUrlResult: Codable, Hashable {
    let bvid: String
    let cid: Int64
    let quality: Int32
    let qualities: [Int32]
    let videoUrl: String
    let backupUrls: [String]
    let audioUrl: String?
    let audioBackupUrls: [String]
    let source: String
    let durationMs: Int64
}

struct RawDanmaku: Codable, Hashable {
    let time: Double
    let text: String
    let mode: Int32
    let color: UInt32
}

struct QrCodeInfo: Codable {
    let url: String
    let qrcodeKey: String
}

struct QrPollResult: Codable {
    let state: String
    let message: String?
    let cookie: String?
}

// MARK: - Bangumi (PGC) and creator series ("course")

struct BangumiItem: Codable, Identifiable, Hashable {
    let seasonId: Int64
    let title: String
    let cover: String
    let score: String
    let indexShow: String
    let totalCount: Int32
    let isFinish: Bool
    var id: Int64 { seasonId }
}

struct BangumiPage: Codable, Hashable {
    let items: [BangumiItem]
    let hasNext: Bool
}

struct BangumiEpisode: Codable, Identifiable, Hashable {
    let epId: Int64
    let bvid: String
    let cid: Int64
    let title: String
    let durationSec: Int64
    var id: Int64 { epId }
}

struct BangumiDetail: Codable, Hashable {
    let seasonId: Int64
    let title: String
    let cover: String
    let score: String
    let area: String
    let episodes: [BangumiEpisode]
}

struct CourseEpisode: Codable, Hashable {
    let bvid: String
    let cid: Int64
    let title: String
    let cover: String
    let durationSec: Int64
    let number: Int32
    let sectionTitle: String
}

struct CourseInfo: Codable, Hashable {
    let seasonId: Int64
    let title: String
    let cover: String
    let epCount: Int32
    let episodes: [CourseEpisode]
}

struct EpisodeEntry: Identifiable, Hashable {
    let bvid: String
    let cid: Int64
    let title: String
    let durationSec: Int64
    let cover: String
    var id: String { "\(bvid)-\(cid)" }
}

func formatCount(_ n: Int64) -> String {
    switch n {
    case ..<10_000:
        return "\(n)"
    case ..<100_000_000:
        return String(format: "%.1f万", Double(n) / 10_000)
    default:
        return String(format: "%.1f亿", Double(n) / 100_000_000)
    }
}

func formatDuration(_ seconds: Int64) -> String {
    let s = max(0, seconds)
    let h = s / 3600
    let m = (s % 3600) / 60
    let sec = s % 60
    if h > 0 { return String(format: "%d:%02d:%02d", h, m, sec) }
    return String(format: "%d:%02d", m, sec)
}

func formatTimestamp(_ ts: Int64) -> String {
    guard ts > 0 else { return "" }
    let date = Date(timeIntervalSince1970: TimeInterval(ts))
    let f = DateFormatter()
    f.locale = Locale(identifier: "zh_CN")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: date)
}
