// JNI bridge: Kotlin <-> bilidesk-ffi C ABI.
// Built with NDK clang; links against libbilidesk_ffi.so (the Rust core).
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include "bilidesk.h"

static jstring take_jstring(JNIEnv *env, char *p) {
    if (p == NULL) {
        const char *err = bilidesk_last_error();
        jstring e = (*env)->NewStringUTF(env, err != NULL ? err : "bilidesk call failed");
        return e;
    }
    jstring out = (*env)->NewStringUTF(env, p);
    bilidesk_string_free(p);
    return out;
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_version(JNIEnv *env, jclass cls) {
    (void)cls;
    const char *v = bilidesk_version();
    return (*env)->NewStringUTF(env, v != NULL ? v : "");
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_avToBv(JNIEnv *env, jclass cls, jlong aid) {
    (void)cls;
    return take_jstring(env, bilidesk_av_to_bv((int64_t)aid));
}

JNIEXPORT jlong JNICALL
Java_com_bilidesk_desk_BilideskNative_bvToAv(JNIEnv *env, jclass cls, jstring bvid) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, bvid, NULL);
    int64_t r = bilidesk_bv_to_av(s);
    (*env)->ReleaseStringUTFChars(env, bvid, s);
    return (jlong)r;
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_extractBvid(JNIEnv *env, jclass cls, jstring text) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, text, NULL);
    char *r = bilidesk_extract_bvid(s);
    (*env)->ReleaseStringUTFChars(env, text, s);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_qualityLabel(JNIEnv *env, jclass cls, jint qn) {
    (void)cls;
    return take_jstring(env, bilidesk_quality_label((int32_t)qn));
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_wbiMixinKey(JNIEnv *env, jclass cls, jstring img, jstring sub) {
    (void)cls;
    const char *i = (*env)->GetStringUTFChars(env, img, NULL);
    const char *s = (*env)->GetStringUTFChars(env, sub, NULL);
    char *r = bilidesk_wbi_mixin_key(i, s);
    (*env)->ReleaseStringUTFChars(env, sub, s);
    (*env)->ReleaseStringUTFChars(env, img, i);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_danmakuXmlToJson(JNIEnv *env, jclass cls, jstring xml) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, xml, NULL);
    char *r = bilidesk_danmaku_xml_to_json(s);
    (*env)->ReleaseStringUTFChars(env, xml, s);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_subtitleToSrt(JNIEnv *env, jclass cls, jstring json) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, json, NULL);
    char *r = bilidesk_subtitle_json_to_srt(s);
    (*env)->ReleaseStringUTFChars(env, json, s);
    return take_jstring(env, r);
}

// ---- HTTP client lifecycle: one native handle per Kotlin instance ----

JNIEXPORT jlong JNICALL
Java_com_bilidesk_desk_BilideskNative_clientNew(JNIEnv *env, jclass cls) {
    (void)cls;
    return (jlong)(intptr_t)bilidesk_client_new(NULL, NULL, NULL, 15000, NULL, NULL);
}

JNIEXPORT void JNICALL
Java_com_bilidesk_desk_BilideskNative_clientFree(JNIEnv *env, jclass cls, jlong handle) {
    (void)env; (void)cls;
    bilidesk_client_free((BiliDeskClient *)(intptr_t)handle);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_viewJson(JNIEnv *env, jclass cls, jlong handle, jstring bvid) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, bvid, NULL);
    char *r = bilidesk_client_view_json((BiliDeskClient *)(intptr_t)handle, s);
    (*env)->ReleaseStringUTFChars(env, bvid, s);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_playUrlJson(
        JNIEnv *env, jclass cls, jlong handle, jstring bvid, jlong cid, jint qn, jint hqAudio) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, bvid, NULL);
    char *r = bilidesk_client_playurl_json(
        (BiliDeskClient *)(intptr_t)handle, s, (int64_t)cid, (int32_t)qn, (int32_t)hqAudio);
    (*env)->ReleaseStringUTFChars(env, bvid, s);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_playUrlMuxedJson(
        JNIEnv *env, jclass cls, jlong handle, jstring bvid, jlong cid, jint qn) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, bvid, NULL);
    char *r = bilidesk_client_playurl_muxed_json(
        (BiliDeskClient *)(intptr_t)handle, s, (int64_t)cid, (int32_t)qn);
    (*env)->ReleaseStringUTFChars(env, bvid, s);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_danmakuJson(
        JNIEnv *env, jclass cls, jlong handle, jlong cid, jint durationSec, jint max) {
    (void)cls;
    char *r = bilidesk_client_danmaku_json(
        (BiliDeskClient *)(intptr_t)handle, (int64_t)cid, (int32_t)durationSec, (int32_t)max);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_searchJson(
        JNIEnv *env, jclass cls, jlong handle, jstring keyword, jint page) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, keyword, NULL);
    char *r = bilidesk_client_search_json(
        (BiliDeskClient *)(intptr_t)handle, s, (uint32_t)page);
    (*env)->ReleaseStringUTFChars(env, keyword, s);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_bangumiRecommendJson(
        JNIEnv *env, jclass cls, jlong handle, jint seasonType, jint order, jint page, jint ps) {
    (void)cls;
    char *r = bilidesk_client_bangumi_recommend_json(
        (BiliDeskClient *)(intptr_t)handle, (int32_t)seasonType, (int32_t)order,
        (uint32_t)page, (int32_t)ps);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_bangumiDetailJson(
        JNIEnv *env, jclass cls, jlong handle, jlong seasonId, jlong epId) {
    (void)cls;
    char *r = bilidesk_client_bangumi_detail_json(
        (BiliDeskClient *)(intptr_t)handle, (int64_t)seasonId, (int64_t)epId);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_courseJson(
        JNIEnv *env, jclass cls, jlong handle, jstring bvid) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, bvid, NULL);
    char *r = bilidesk_client_course_json((BiliDeskClient *)(intptr_t)handle, s);
    (*env)->ReleaseStringUTFChars(env, bvid, s);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_qrGenerateJson(JNIEnv *env, jclass cls, jlong handle) {
    (void)cls;
    char *r = bilidesk_client_qr_generate_json((BiliDeskClient *)(intptr_t)handle);
    return take_jstring(env, r);
}

JNIEXPORT jstring JNICALL
Java_com_bilidesk_desk_BilideskNative_qrPollJson(
        JNIEnv *env, jclass cls, jlong handle, jstring key) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, key, NULL);
    char *r = bilidesk_client_qr_poll_json((BiliDeskClient *)(intptr_t)handle, s);
    (*env)->ReleaseStringUTFChars(env, key, s);
    return take_jstring(env, r);
}

JNIEXPORT void JNICALL
Java_com_bilidesk_desk_BilideskNative_setCookie(
        JNIEnv *env, jclass cls, jlong handle, jstring cookie) {
    (void)cls;
    const char *s = (*env)->GetStringUTFChars(env, cookie, NULL);
    bilidesk_client_set_cookie((BiliDeskClient *)(intptr_t)handle, s);
    (*env)->ReleaseStringUTFChars(env, cookie, s);
}
