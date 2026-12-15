package com.bilidesk.desk

import android.content.Context
import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
import org.json.JSONArray
import org.json.JSONObject

data class SearchItem(
    val bvid: String,
    val title: String,
    val author: String,
    val play: Long,
    val duration: String,
    val cover: String,
)

data class VideoPage(val cid: Long, val page: Int, val part: String, val duration: Long)

data class VideoInfo(
    val bvid: String,
    val cid: Long,
    val title: String,
    val desc: String,
    val pic: String,
    val duration: Long,
    val ownerName: String,
    val view: Long,
    val danmaku: Long,
    val like: Long,
    val coin: Long,
    val favorite: Long,
    val pages: List<VideoPage>,
)

data class PlayUrlResult(
    val quality: Int,
    val qualities: List<Int>,
    val videoUrl: String,
    val durationMs: Long,
)

data class RawDanmaku(val time: Double, val text: String, val mode: Int, val color: Int)

data class QrCodeInfo(val url: String, val qrcodeKey: String)

data class QrPollResult(val state: String, val message: String?, val cookie: String?)

data class BangumiItem(
    val seasonId: Long,
    val title: String,
    val cover: String,
    val score: String,
    val indexShow: String,
    val totalCount: Int,
    val isFinish: Boolean,
)

data class BangumiPage(val items: List<BangumiItem>, val hasNext: Boolean)

data class BangumiEpisode(
    val epId: Long,
    val bvid: String,
    val cid: Long,
    val title: String,
    val durationSec: Long,
)

data class BangumiDetail(
    val seasonId: Long,
    val title: String,
    val cover: String,
    val score: String,
    val area: String,
    val episodes: List<BangumiEpisode>,
)

data class CourseEpisode(
    val bvid: String,
    val cid: Long,
    val title: String,
    val cover: String,
    val durationSec: Long,
    val number: Int,
    val sectionTitle: String,
)

data class CourseInfo(
    val seasonId: Long,
    val title: String,
    val cover: String,
    val epCount: Int,
    val episodes: List<CourseEpisode>,
)

/** One row in the shared episode list; passed to EpisodeListActivity. */
data class EpisodeEntry(
    val bvid: String,
    val cid: Long,
    val title: String,
    val durationSec: Long,
    val cover: String,
) : java.io.Serializable

/** Headers the Bilibili CDN requires for media requests. */
object BiliHTTP {
    const val userAgent =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
}

/** Shared native client + JSON helpers for the Android UI. */
object BiliClient {
    private var handle = 0L
    private lateinit var prefs: SharedPreferences
    private val main = Handler(Looper.getMainLooper())

    fun init(context: Context) {
        if (handle != 0L) return
        prefs = context.applicationContext.getSharedPreferences("bilidesk", Context.MODE_PRIVATE)
        handle = BilideskNative.clientNew()
        val saved = cookie()
        if (saved.isNotEmpty()) BilideskNative.setCookie(handle, saved)
    }

    fun cookie(): String = if (::prefs.isInitialized) prefs.getString("cookie", "") ?: "" else ""

    fun saveCookie(value: String) {
        prefs.edit().putString("cookie", value).apply()
        if (handle != 0L) BilideskNative.setCookie(handle, value)
    }

    fun logout() {
        prefs.edit().remove("cookie").apply()
        if (handle != 0L) BilideskNative.setCookie(handle, "")
    }

    /** Runs a blocking native call + parser off the main thread. */
    private fun <T> run(block: () -> String, parse: (String) -> T, done: (T?, String?) -> Unit) {
        Thread {
            var value: T? = null
            var error: String? = null
            var raw = ""
            try {
                raw = block()
                value = parse(raw)
            } catch (t: Throwable) {
                // Native failures arrive as plain error text instead of JSON.
                error = if (raw.isNotEmpty()) raw.take(200) else (t.message ?: "请求失败")
            }
            main.post { done(value, error) }
        }.start()
    }

    fun search(keyword: String, done: (List<SearchItem>?, String?) -> Unit) {
        run({ BilideskNative.searchJson(handle, keyword, 1) }, ::parseSearch, done)
    }

    fun view(bvid: String, done: (VideoInfo?, String?) -> Unit) {
        run({ BilideskNative.viewJson(handle, bvid) }, ::parseView, done)
    }

    fun bangumiList(page: Int, done: (BangumiPage?, String?) -> Unit) {
        run(
            { BilideskNative.bangumiRecommendJson(handle, 1, 0, page, 25) },
            ::parseBangumiPage,
            done,
        )
    }

    fun bangumiDetail(seasonId: Long, done: (BangumiDetail?, String?) -> Unit) {
        run({ BilideskNative.bangumiDetailJson(handle, seasonId, 0L) }, ::parseBangumiDetail, done)
    }

    fun course(bvid: String, done: (CourseInfo?, String?) -> Unit) {
        run({ BilideskNative.courseJson(handle, bvid) }, ::parseCourse, done)
    }

    fun playUrlMuxed(bvid: String, cid: Long, qn: Int, done: (PlayUrlResult?, String?) -> Unit) {
        run({ BilideskNative.playUrlMuxedJson(handle, bvid, cid, qn) }, ::parsePlayUrl, done)
    }

    fun danmaku(cid: Long, durationSec: Int, done: (List<RawDanmaku>?, String?) -> Unit) {
        run({ BilideskNative.danmakuJson(handle, cid, durationSec, 1200) }, { parseDanmaku(it) }, done)
    }

    fun qrGenerate(done: (QrCodeInfo?, String?) -> Unit) {
        run({ BilideskNative.qrGenerateJson(handle) }, ::parseQr, done)
    }

    fun qrPoll(key: String, done: (QrPollResult?, String?) -> Unit) {
        run({ BilideskNative.qrPollJson(handle, key) }, ::parseQrPoll, done)
    }

    // ------------------------------------------------------------ parsing

    private fun parseSearch(raw: String): List<SearchItem> {
        val arr = JSONArray(raw)
        val out = ArrayList<SearchItem>(arr.length())
        for (i in 0 until arr.length()) {
            val o = arr.getJSONObject(i)
            out.add(
                SearchItem(
                    bvid = o.optString("bvid"),
                    title = o.optString("title"),
                    author = o.optString("author"),
                    play = o.optLong("play"),
                    duration = o.optString("duration"),
                    cover = o.optString("cover"),
                )
            )
        }
        return out
    }

    private fun parseBangumiPage(raw: String): BangumiPage {
        val o = JSONObject(raw)
        val arr = o.optJSONArray("items") ?: JSONArray()
        val items = ArrayList<BangumiItem>(arr.length())
        for (i in 0 until arr.length()) {
            val it = arr.getJSONObject(i)
            items.add(
                BangumiItem(
                    seasonId = it.optLong("season_id"),
                    title = it.optString("title"),
                    cover = it.optString("cover"),
                    score = it.optString("score"),
                    indexShow = it.optString("index_show"),
                    totalCount = it.optInt("total_count"),
                    isFinish = it.optBoolean("is_finish"),
                )
            )
        }
        return BangumiPage(items, o.optBoolean("has_next"))
    }

    private fun parseBangumiDetail(raw: String): BangumiDetail {
        val o = JSONObject(raw)
        val arr = o.optJSONArray("episodes") ?: JSONArray()
        val episodes = ArrayList<BangumiEpisode>(arr.length())
        for (i in 0 until arr.length()) {
            val ep = arr.getJSONObject(i)
            episodes.add(
                BangumiEpisode(
                    epId = ep.optLong("ep_id"),
                    bvid = ep.optString("bvid"),
                    cid = ep.optLong("cid"),
                    title = ep.optString("title"),
                    durationSec = ep.optLong("duration_sec"),
                )
            )
        }
        return BangumiDetail(
            seasonId = o.optLong("season_id"),
            title = o.optString("title"),
            cover = o.optString("cover"),
            score = o.optString("score"),
            area = o.optString("area"),
            episodes = episodes,
        )
    }

    private fun parseCourse(raw: String): CourseInfo? {
        if (raw.trim() == "null") return null
        val o = JSONObject(raw)
        val arr = o.optJSONArray("episodes") ?: JSONArray()
        val episodes = ArrayList<CourseEpisode>(arr.length())
        for (i in 0 until arr.length()) {
            val ep = arr.getJSONObject(i)
            episodes.add(
                CourseEpisode(
                    bvid = ep.optString("bvid"),
                    cid = ep.optLong("cid"),
                    title = ep.optString("title"),
                    cover = ep.optString("cover"),
                    durationSec = ep.optLong("duration_sec"),
                    number = ep.optInt("number"),
                    sectionTitle = ep.optString("section_title"),
                )
            )
        }
        return CourseInfo(
            seasonId = o.optLong("season_id"),
            title = o.optString("title"),
            cover = o.optString("cover"),
            epCount = o.optInt("ep_count"),
            episodes = episodes,
        )
    }

    private fun parseView(raw: String): VideoInfo {
        val o = JSONObject(raw)
        val owner = o.optJSONObject("owner") ?: JSONObject()
        val stat = o.optJSONObject("stat") ?: JSONObject()
        val pages = ArrayList<VideoPage>()
        val arr = o.optJSONArray("pages") ?: JSONArray()
        for (i in 0 until arr.length()) {
            val p = arr.getJSONObject(i)
            pages.add(
                VideoPage(
                    cid = p.optLong("cid"),
                    page = p.optInt("page"),
                    part = p.optString("part"),
                    duration = p.optLong("duration"),
                )
            )
        }
        return VideoInfo(
            bvid = o.optString("bvid"),
            cid = o.optLong("cid"),
            title = o.optString("title"),
            desc = o.optString("desc"),
            pic = o.optString("pic"),
            duration = o.optLong("duration"),
            ownerName = owner.optString("name"),
            view = stat.optLong("view"),
            danmaku = stat.optLong("danmaku"),
            like = stat.optLong("like"),
            coin = stat.optLong("coin"),
            favorite = stat.optLong("favorite"),
            pages = pages,
        )
    }

    private fun parsePlayUrl(raw: String): PlayUrlResult {
        val o = JSONObject(raw)
        val qArr = o.optJSONArray("qualities") ?: JSONArray()
        val qualities = ArrayList<Int>(qArr.length())
        for (i in 0 until qArr.length()) qualities.add(qArr.getInt(i))
        return PlayUrlResult(
            quality = o.optInt("quality"),
            qualities = qualities,
            videoUrl = o.optString("video_url"),
            durationMs = o.optLong("duration_ms"),
        )
    }

    private fun parseDanmaku(raw: String): List<RawDanmaku> {
        val arr = JSONArray(raw)
        val out = ArrayList<RawDanmaku>(arr.length())
        for (i in 0 until arr.length()) {
            val o = arr.getJSONObject(i)
            out.add(
                RawDanmaku(
                    time = o.optDouble("time", 0.0),
                    text = o.optString("text"),
                    mode = o.optInt("mode", 1),
                    color = o.optInt("color", 0xFFFFFF),
                )
            )
        }
        return out
    }

    private fun parseQr(raw: String): QrCodeInfo {
        val o = JSONObject(raw)
        return QrCodeInfo(url = o.optString("url"), qrcodeKey = o.optString("qrcode_key"))
    }

    private fun parseQrPoll(raw: String): QrPollResult {
        val o = JSONObject(raw)
        return QrPollResult(
            state = o.optString("state"),
            message = if (o.isNull("message")) null else o.optString("message"),
            cookie = if (o.isNull("cookie")) null else o.optString("cookie"),
        )
    }
}

object Format {
    fun count(n: Long): String = when {
        n < 10_000 -> n.toString()
        n < 100_000_000 -> String.format("%.1f万", n / 10_000.0)
        else -> String.format("%.1f亿", n / 100_000_000.0)
    }

    fun duration(seconds: Long): String {
        val s = maxOf(0L, seconds)
        val h = s / 3600
        val m = (s % 3600) / 60
        val sec = s % 60
        return if (h > 0) String.format("%d:%02d:%02d", h, m, sec) else String.format("%d:%02d", m, sec)
    }

    fun quality(qn: Int): String = BilideskNative.qualityLabel(qn).ifEmpty { "${qn}P" }
}
