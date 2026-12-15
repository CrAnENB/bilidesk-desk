package com.bilidesk.desk

import android.util.Log

/** Kotlin mirror of the JNI bridge in jni/bilidesk_jni.c. */
object BilideskNative {
    init {
        System.loadLibrary("bilidesk_ffi")
        System.loadLibrary("bilidesk_jni")
    }

    external fun version(): String
    external fun avToBv(aid: Long): String
    external fun bvToAv(bvid: String): Long
    external fun extractBvid(text: String): String
    external fun qualityLabel(qn: Int): String
    external fun wbiMixinKey(img: String, sub: String): String
    external fun danmakuXmlToJson(xml: String): String
    external fun subtitleToSrt(json: String): String

    external fun clientNew(): Long
    external fun clientFree(handle: Long)
    external fun viewJson(handle: Long, bvid: String): String
    external fun playUrlJson(handle: Long, bvid: String, cid: Long, qn: Int, hqAudio: Int): String
    external fun playUrlMuxedJson(handle: Long, bvid: String, cid: Long, qn: Int): String
    external fun danmakuJson(handle: Long, cid: Long, durationSec: Int, max: Int): String
    external fun searchJson(handle: Long, keyword: String, page: Int): String
    external fun bangumiRecommendJson(handle: Long, seasonType: Int, order: Int, page: Int, ps: Int): String
    external fun bangumiDetailJson(handle: Long, seasonId: Long, epId: Long): String
    external fun courseJson(handle: Long, bvid: String): String
    external fun qrGenerateJson(handle: Long): String
    external fun qrPollJson(handle: Long, key: String): String
    external fun setCookie(handle: Long, cookie: String)

    /** Run a native string call off the UI thread; all FFI calls are blocking. */
    fun background(block: () -> String, done: (String) -> Unit) {
        Thread {
            val r = try {
                block()
            } catch (t: Throwable) {
                Log.e("BiliDesk", "native call failed", t)
                "ERROR: ${t.message}"
            }
            android.os.Handler(android.os.Looper.getMainLooper()).post { done(r) }
        }.start()
    }
}
