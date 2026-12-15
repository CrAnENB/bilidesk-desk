/* bilidesk.h - C ABI for the Rust BiliDesk core (bilidesk-ffi).
 *
 * Conventions:
 *   - All strings are UTF-8.
 *   - Strings returned as `char *` are owned by the caller; release with
 *     bilidesk_string_free(). `const char *` returns are static / thread-local.
 *   - NULL means failure (except documented nullable results). Call
 *     bilidesk_last_error() on the same thread for the message.
 *   - None of the functions throw across the ABI; panics are caught.
 */
#ifndef BILIDESK_H
#define BILIDESK_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ---------------------------------------------------------------- basics */

const char *bilidesk_version(void);
void bilidesk_string_free(char *s);
const char *bilidesk_last_error(void);

/* ---------------------------------------------------------------- pure helpers */

/* 1 -> "BV1xx411c7mD". NULL when aid <= 0. */
char *bilidesk_av_to_bv(int64_t aid);
/* "BV1xx411c7mD" -> av number; 0 on invalid input. */
int64_t bilidesk_bv_to_av(const char *bvid);
/* First BV id inside text/URL; NULL when absent. */
char *bilidesk_extract_bvid(const char *text);
/* Windows-safe download file stem; never returns an empty string. */
char *bilidesk_sanitize_filename(const char *name);
/* qn -> label, e.g. 80 -> "1080P". */
char *bilidesk_quality_label(int32_t qn);

/* 32-char WBI mixin key from nav img/sub filenames; NULL when unavailable. */
char *bilidesk_wbi_mixin_key(const char *img_key, const char *sub_key);

/* Sign {"k":"v"} with WBI keys; wts <= 0 uses current unix time.
 * Returns "k=v&...&wts=..&w_rid=..". */
char *bilidesk_wbi_sign_query(const char *img_key, const char *sub_key,
                              const char *query_json, int64_t wts);

/* ---------------------------------------------------------------- media helpers */

/* Bilibili XML -> JSON array of RawDanmaku {time,text,mode,color}. */
char *bilidesk_danmaku_xml_to_json(const char *xml);
/* JSON array of RawDanmaku -> Bilibili XML. */
char *bilidesk_danmaku_xml_from_json(const char *json);
/* seg.so protobuf body -> JSON array of RawDanmaku. max_count==0 means unlimited. */
char *bilidesk_parse_protobuf_segments_json(const uint8_t *data, size_t len,
                                            size_t max_count);
/* Subtitle body JSON ({"body":[...]}) -> SRT / plain text. */
char *bilidesk_subtitle_json_to_srt(const char *json);
char *bilidesk_subtitle_json_to_text(const char *json);
/* SponsorBlock API JSON -> filtered JSON array of SponsorSegment. */
char *bilidesk_sponsorblock_filter_json(const char *json, int64_t cid,
                                        const char *categories_csv);
/* JSON array of DashVideoTrack -> chosen track JSON; NULL when none fits. */
char *bilidesk_select_dash_video_json(const char *tracks_json, int32_t requested_qn);

/* ---------------------------------------------------------------- HTTP client */

typedef struct BiliDeskClient BiliDeskClient;

/* NULL api_base/passport_base -> production defaults; NULL cookie -> empty;
 * NULL wbi_img/wbi_sub -> keys fetched from nav. timeout_ms==0 -> 15 s. */
BiliDeskClient *bilidesk_client_new(const char *api_base, const char *passport_base,
                                    const char *cookie, uint64_t timeout_ms,
                                    const char *wbi_img, const char *wbi_sub);
void bilidesk_client_free(BiliDeskClient *client);
void bilidesk_client_set_cookie(BiliDeskClient *client, const char *cookie);

/* All JSON results mirror the matching bilidesk-core serde structs. */
char *bilidesk_client_nav_json(BiliDeskClient *client);
char *bilidesk_client_view_json(BiliDeskClient *client, const char *bvid);
char *bilidesk_client_playurl_json(BiliDeskClient *client, const char *bvid,
                                   int64_t cid, int32_t qn, int high_quality_audio);
/* Muxed single MP4 (durl, fnval=1) with audio — for in-app players. */
char *bilidesk_client_playurl_muxed_json(BiliDeskClient *client, const char *bvid,
                                         int64_t cid, int32_t qn);
char *bilidesk_client_search_json(BiliDeskClient *client, const char *keyword,
                                  uint32_t page);
/* PGC bangumi: recommendations + detail/episodes (unsigned PGC endpoints). */
char *bilidesk_client_bangumi_recommend_json(BiliDeskClient *client, int32_t season_type,
                                             int32_t order, uint32_t page, int32_t ps);
char *bilidesk_client_bangumi_detail_json(BiliDeskClient *client, int64_t season_id,
                                          int64_t ep_id);
/* Creator series / "course". Returns JSON "null" when the video is not in a series. */
char *bilidesk_client_course_json(BiliDeskClient *client, const char *bvid);
char *bilidesk_client_danmaku_json(BiliDeskClient *client, int64_t cid,
                                   int32_t duration_sec, int32_t max);
char *bilidesk_client_player_info_json(BiliDeskClient *client, const char *bvid,
                                       int64_t cid);
char *bilidesk_client_fetch_subtitle_srt(BiliDeskClient *client, const char *url);
char *bilidesk_client_qr_generate_json(BiliDeskClient *client);
char *bilidesk_client_qr_poll_json(BiliDeskClient *client, const char *qrcode_key);

#ifdef __cplusplus
}
#endif

#endif /* BILIDESK_H */
