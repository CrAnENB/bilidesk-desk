import Foundation

/// Swift facade over the Rust C ABI. All calls are blocking; use `background`.
public final class BilideskNative {
    public static let shared = BilideskNative()

    private init() {}

    // MARK: - pure helpers

    public var version: String {
        String(cString: bilidesk_version())
    }

    public func avToBv(_ aid: Int64) -> String? {
        take(bilidesk_av_to_bv(aid))
    }

    public func bvToAv(_ bvid: String) -> Int64 {
        bilidesk_bv_to_av(bvid)
    }

    public func extractBvid(_ text: String) -> String? {
        take(bilidesk_extract_bvid(text))
    }

    public func qualityLabel(_ qn: Int32) -> String? {
        take(bilidesk_quality_label(qn))
    }

    public func wbiMixinKey(img: String, sub: String) -> String? {
        take(bilidesk_wbi_mixin_key(img, sub))
    }

    public func danmakuXmlToJson(_ xml: String) -> String? {
        take(bilidesk_danmaku_xml_to_json(xml))
    }

    public func subtitleToSrt(_ json: String) -> String? {
        take(bilidesk_subtitle_json_to_srt(json))
    }

    // MARK: - HTTP client

    public func viewJson(bvid: String) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_view_json(c, bvid))
    }

    public func playUrlJson(bvid: String, cid: Int64, qn: Int32 = 80, hqAudio: Bool = false) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_playurl_json(c, bvid, cid, qn, hqAudio ? 1 : 0))
    }

    public func playUrlMuxedJson(bvid: String, cid: Int64, qn: Int32) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_playurl_muxed_json(c, bvid, cid, qn))
    }

    public func searchJson(keyword: String, page: UInt32 = 1) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_search_json(c, keyword, page))
    }

    public func bangumiRecommendJson(seasonType: Int32, order: Int32, page: UInt32, ps: Int32) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_bangumi_recommend_json(c, seasonType, order, page, ps))
    }

    public func bangumiDetailJson(seasonId: Int64, epId: Int64) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_bangumi_detail_json(c, seasonId, epId))
    }

    public func courseJson(bvid: String) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_course_json(c, bvid))
    }

    public func danmakuJson(cid: Int64, durationSec: Int32 = 0, max: Int32 = 6000) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_danmaku_json(c, cid, durationSec, max))
    }

    public func qrGenerateJson() -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_qr_generate_json(c))
    }

    public func qrPollJson(qrcodeKey: String) -> String? {
        guard let c = client else { return nil }
        return take(bilidesk_client_qr_poll_json(c, qrcodeKey))
    }

    public func setCookie(_ cookie: String) {
        ensureClient()
        guard let c = client else { return }
        bilidesk_client_set_cookie(c, cookie)
    }

    private var client: OpaquePointer? = nil

    public func ensureClient() {
        if client == nil {
            client = bilidesk_client_new(nil, nil, nil, 15_000, nil, nil)
        }
    }

    deinit {
        if let c = client { bilidesk_client_free(c) }
    }

    // MARK: - memory

    private func take(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else {
            let msg = String(cString: bilidesk_last_error())
            lastError = msg.isEmpty ? "bilidesk call failed" : msg
            return nil
        }
        defer { bilidesk_string_free(p) }
        return String(cString: p)
    }

    public private(set) var lastError: String = ""

    /// Run a blocking native call off the main thread.
    public func background(_ block: @escaping () -> String?, done: @escaping (String) -> Void) {
        DispatchQueue.global(qos: .userInitiated).async {
            let result = block() ?? "ERROR: \(self.lastError)"
            DispatchQueue.main.async { done(result) }
        }
    }
}
