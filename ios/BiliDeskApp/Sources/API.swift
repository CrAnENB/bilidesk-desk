import Foundation
import Security

enum APIError: LocalizedError {
    case message(String)

    var errorDescription: String? {
        switch self {
        case .message(let m): return m
        }
    }
}

/// Keychain-backed storage for the Bilibili credential cookie (SESSDATA etc.).
enum CookieStore {
    private static let service = "com.bilidesk.desk"
    private static let account = "bilibili-cookie"

    static func load() -> String {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data,
              let text = String(data: data, encoding: .utf8) else { return "" }
        return text
    }

    static func save(_ cookie: String) {
        delete()
        guard !cookie.isEmpty, let data = cookie.data(using: .utf8) else { return }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        SecItemAdd(query as CFDictionary, nil)
    }

    static func delete() {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
    }
}

enum BiliHTTP {
    static let userAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"

    /// Headers the Bilibili CDN requires for media requests.
    static func streamHeaders() -> [String: String] {
        var headers = [
            "Referer": "https://www.bilibili.com/",
            "User-Agent": userAgent,
            "Origin": "https://www.bilibili.com",
        ]
        let cookie = CookieStore.load()
        if !cookie.isEmpty { headers["Cookie"] = cookie }
        return headers
    }
}

/// Async facade over the Rust FFI client (all native calls are blocking and run
/// on one serial worker queue).
final class BiliAPI {
    static let shared = BiliAPI()

    private let native = BilideskNative.shared
    private let worker = DispatchQueue(label: "com.bilidesk.api", qos: .userInitiated)
    private let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()
    private var started = false

    private init() {}

    /// Must run on `worker`.
    private func prepare() {
        if !started {
            started = true
            native.ensureClient()
            let cookie = CookieStore.load()
            if !cookie.isEmpty { native.setCookie(cookie) }
        }
    }

    func search(keyword: String, page: Int = 1) async throws -> [SearchItem] {
        try await call { self.native.searchJson(keyword: keyword, page: UInt32(page)) }
    }

    func view(bvid: String) async throws -> VideoInfo {
        try await call { self.native.viewJson(bvid: bvid) }
    }

    func bangumiList(page: Int, ps: Int = 25) async throws -> BangumiPage {
        try await call {
            self.native.bangumiRecommendJson(seasonType: 1, order: 0, page: UInt32(page), ps: Int32(ps))
        }
    }

    func bangumiDetail(seasonId: Int64) async throws -> BangumiDetail {
        try await call { self.native.bangumiDetailJson(seasonId: seasonId, epId: 0) }
    }

    /// Returns nil when the video is not part of a creator series.
    func course(bvid: String) async throws -> CourseInfo? {
        let text: String = try await withCheckedThrowingContinuation { (cont: CheckedContinuation<String, Error>) in
            worker.async {
                self.prepare()
                if let s = self.native.courseJson(bvid: bvid) {
                    cont.resume(returning: s)
                } else {
                    cont.resume(throwing: APIError.message(self.native.lastError))
                }
            }
        }
        guard text != "null", let data = text.data(using: .utf8) else { return nil }
        do {
            return try decoder.decode(CourseInfo.self, from: data)
        } catch {
            throw APIError.message("数据解析失败: \(error.localizedDescription)")
        }
    }

    func playUrlMuxed(bvid: String, cid: Int64, qn: Int32) async throws -> PlayUrlResult {
        try await call { self.native.playUrlMuxedJson(bvid: bvid, cid: cid, qn: qn) }
    }

    func danmaku(cid: Int64, duration: Int, limit: Int = 1200) async throws -> [RawDanmaku] {
        try await call { self.native.danmakuJson(cid: cid, durationSec: Int32(duration), max: Int32(limit)) }
    }

    func qrGenerate() async throws -> QrCodeInfo {
        try await call { self.native.qrGenerateJson() }
    }

    func qrPoll(key: String) async throws -> QrPollResult {
        try await call { self.native.qrPollJson(qrcodeKey: key) }
    }

    func saveCookie(_ cookie: String) {
        CookieStore.save(cookie)
        worker.async {
            self.prepare()
            self.native.setCookie(cookie)
        }
    }

    func logout() {
        CookieStore.delete()
        worker.async {
            self.prepare()
            self.native.setCookie("")
        }
    }

    var hasCookie: Bool { !CookieStore.load().isEmpty }

    private func call<T: Decodable>(_ work: @escaping () -> String?) async throws -> T {
        let text: String = try await withCheckedThrowingContinuation { (cont: CheckedContinuation<String, Error>) in
            worker.async {
                self.prepare()
                if let s = work() {
                    cont.resume(returning: s)
                } else {
                    cont.resume(throwing: APIError.message(self.native.lastError))
                }
            }
        }
        guard let data = text.data(using: .utf8) else {
            throw APIError.message("返回内容编码错误")
        }
        do {
            return try decoder.decode(T.self, from: data)
        } catch {
            throw APIError.message("数据解析失败: \(error.localizedDescription)")
        }
    }
}
