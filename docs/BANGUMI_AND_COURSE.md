# 番剧与课程接口接入方案

## 1. 范围与定义

- **番剧（PGC）**：动画、影视、纪录片、电视剧、综艺。实现列表、详情选集、取流播放。
- **课程**：这里指 UP 主的 **UGC 视频合集**（`ugc_season`），不是 B 站课堂（cheese）。后者没有接口文档，不在本次范围。
- **权限**：付费/大会员内容按登录账号本身权限走，接口返回什么就是什么；不绕过鉴权。
- **不做**：新依赖、缓存层、追番写入、B 站课堂、DASH 取流改造。

## 2. 数据流

```text
App (Kotlin / SwiftUI)
        │  JSON 参数
        ▼
FFI (bilidesk_client_*_json)   ← C ABI
        │
        ▼
bilidesk-core / BiliClient     ← 统一发请求、WBI、Referer、限流退避
        │
        ▼
B 站 Open API  →  纯解析函数  →  JSON 结果回传 App
```

App 只负责画界面；所有接口、签名、解析都在 Rust 内核，两端共用一份实现。

## 3. 接口清单

| 功能 | 端点 | 签名 | 载荷键 | 客户端方法 |
|---|---|---|---|---|
| 番剧列表 | `/pgc/season/index/result` | 否 | `data.list` | `bangumi_recommend(season_type, order, page, ps)` |
| 番剧详情+选集 | `/pgc/view/web/season` | 否 | **根 `result`** | `bangumi_detail(season_id, ep_id)` |
| 课程合集 | `/x/web-interface/view` | 否 | `data.ugc_season` | `course(bvid)` |
| 分集取流 | `/x/player/playurl` | 复用现有 | `data` | `playurl_muxed(bvid, cid, qn)` |

关键点：

- 番剧详情的内容在**根 `result`**，不是常见的 `data`；选集是顶层 `episodes`，不是 `section[]`。
- PGC 两个端点不需要 WBI 签名；通用视频接口沿用现有签名逻辑。
- 每集自带 `bvid` + `cid`，取流直接复用现有 `playurl_muxed`（`fnval=1`，单条带音轨 MP4），无需为番剧另写取流。
- `season_id` 与 `ep_id` 二选一传入，另一个给 0；至少一个大于 0，否则返回参数错误。

### 参数

- `season_type`：`1` 动画 / `2` 电影 / `3` 纪录片 / `5` 电视剧 / `7` 综艺。
- `order`：`0` 最近更新 / `1` 弹幕 / `2` 播放 / `3` 追番 / `4` 评分 / `5` 开播。
- `page` 从 1 开始；`ps` 限 1–50，默认 25。

## 4. 数据模型

```text
BangumiItem     season_id, media_id, title, cover, subtitle, season_type,
                season_type_name, badge, score, index_show, total_count,
                is_finish, url
BangumiDetail   season_id, title, subtitle, cover, evaluate, season_type_name,
                season_type, score, follow_count, area, styles, renewal,
                episodes[]
BangumiEpisode  ep_id, aid, cid, bvid, title, long_title, cover,
                duration_sec, pub_time, is_aired
CourseInfo      season_id, mid, title, cover, intro, ep_count,
                sections[], episodes[]
CourseEpisode   bvid, aid, cid, title, cover, duration_sec, pubdate,
                view_count, number, section_title
```

解析口径（都是实测踩过的坑）：

- PGC 的 `duration` 是**毫秒**，转成秒输出；UGC 合集 `arc.duration` 是**秒**，不转换。
- 没有 `bvid` 的分集直接丢弃（无播放键）；空分组也丢弃。
- 合集按 `sections[]` 原始顺序展开，再统一从 1 编号，不按发布时间排序。
- 标题里的 `<em>` 高亮标签会被剥掉；`//i0.hdslb.com/...` 补成 `https://`。
- `season_type_name` 在列表里常为空，详情里从 `show_season_type.name` 兜底。
- `score` 为 `"0"` / `"0.0"` 时输出空串，避免界面显示 0 分。

## 5. 鉴权、错误处理、分页

- Cookie / UA / Referer / buvid 复用 `ClientConfig`，登录态由现有扫码登录写入；新接口不新存密钥。
- `code != 0` 统一转成中文错误信息；HTTP 412 触发退避重试，403 触发 WBI 刷新（现有机制）。
- 分页靠 `page` / `ps`，列表返回空数组即到末页；番剧详情一次返回全部顶层 `episodes`。
- 合集 `ep_count` 可能大于实际返回的 `episodes.len()`（接口只带前若干集）。需要补全时另行请求 `seasons_archives_list`；本次未实现，界面按已返回集数展示。

## 6. 配置

复制 `config.example.env` 为 `.env` 按需修改，所有项都有默认值，不改也能跑：

| 变量名 | 默认值 | 说明 |
|---|---|---|
| `BILI_API_BASE` | `https://api.bilibili.com` | API 基址 |
| `BILI_PASSPORT_BASE` | `https://passport.bilibili.com` | 登录基址 |
| `BILI_REFERER` | `https://www.bilibili.com/` | 请求 Referer |
| `BILI_HTTP_TIMEOUT_SEC` | `15` | 请求超时 |
| `BILI_RISK_RETRY_MAX` | `2` | 412 重试次数 |
| `BILI_RISK_BACKOFF_MS` | `1500` | 退避毫秒 |
| `BILI_BANGUMI_PS` | `25` | 列表每页条数 |
| `BILI_BANGUMI_ORDER` | `0` | 列表排序 |

Windows 中文路径编译 Rust 时把 `CARGO_TARGET_DIR` 指向纯英文目录。

## 7. 调用示例

### CLI

```bash
# 番剧列表（动画，最近更新，第 1 页，3 条）
bilidesk bangumi-list --season-type 1 --order 0 --page 1 --ps 3

# 番剧详情（按 season_id 或 ep_id）
bilidesk bangumi-detail --sid 28747
bilidesk bangumi-detail --epid 1000001

# 课程合集（视频不在合集里时输出 null）
bilidesk course BV1UbmgBFExH

# 取流（用上一步拿到的 bvid + cid）
bilidesk playurl BV1vT411d7QE --cid 1022370693 --qn 64 --muxed
```

### C ABI

声明见 `rust/include/bilidesk.h`：

```c
char *bilidesk_client_bangumi_recommend_json(BiliDeskClient *client,
        int32_t season_type, int32_t order, uint32_t page, int32_t ps);
char *bilidesk_client_bangumi_detail_json(BiliDeskClient *client,
        int64_t season_id, int64_t ep_id);
char *bilidesk_client_course_json(BiliDeskClient *client, const char *bvid);
```

返回值需由调用方用 `bilidesk_client_free_string` 释放。`NULL` 表示请求失败；`course_json` 返回字符串 `"null"` 表示视频不属于任何合集，这两种情况要分开处理。

### App 界面

- Android：首页顶部「番剧」「课程」两个入口。番剧页分页列表 → 详情选集；课程页输入合集内任意 BV 号 → 选集。两端共用 `EpisodeListActivity`，点选进入原有 `PlayerActivity`。
- iOS：首页顶部两个入口。番剧列表 → 详情 → `EpisodeListView`；课程页输入 BV 号 → `EpisodeListView`。选集后全屏进入原有 `PlayerView`。
- 界面只做展示与跳转；请求、解析、错误提示全部来自内核 JSON。

## 8. 验证记录

在本机 Windows 执行（测试环境 `CARGO_TARGET_DIR` 指向英文目录）：

```bash
cargo test --workspace                    # 144 tests passed
cargo build -p bilidesk-cli
bilidesk bangumi-list --season-type 1 --page 1 --ps 3
bilidesk bangumi-detail --sid 28747
bilidesk course BV1UbmgBFExH
bilidesk playurl BV1vT411d7QE --cid 1022370693 --qn 64 --muxed
bilidesk playurl BV1UbmgBFExH --cid 34660880103 --qn 64 --muxed
```

真实接口结果：

- 番剧列表：成功返回动画列表。
- 番剧详情 `ss28747`（凡人修仙传）：325 集，`score` / `area` / 首集 `bvid`+`cid` 解析正确。
- 课程 `BV1UbmgBFExH`：9 集、2 个分组，序号与分组名正确。
- 番剧与课程首集均成功取到带音轨的播放地址。

测试覆盖：7 个纯解析单元测试 + 6 个 HTTP mock 测试（列表/详情/课程/错误路径），加上原有测试共 144 个通过；CI 仓库副本同样全绿。

Android 端也已在本机重编并打包：

```bash
cargo build --release -p bilidesk-ffi --target aarch64-linux-android
cargo build --release -p bilidesk-ffi --target x86_64-linux-android
# NDK clang 编 jni/bilidesk_jni.c，llvm-nm 可见 3 个新 JNI 符号
./gradlew assembleDebug
```

- `BUILD SUCCESSFUL in 57s`；仅一条 `getSerializableExtra` 弃用警告，不影响功能。
- `arm64-v8a` APK sha256 `4822a2bedd8be18c58803ee0afd66051a5a8041e3570431563499fdda27d0593`
- `x86_64` APK sha256 `776aeaf5c59591e101a36e8c7a469770fc15e934b0d1bd5a2130f85f18b1ef4c`
- iOS 侧本机没有 Swift 编译器，未本地编译；由 GitHub Actions `macos-15` 验证。
  - run `49559868605`（内核提交 `2f2b1ec`）：成功。
  - run `49562150940`（界面提交 `020bdb1`）：成功，产物 `bilidesk-ios-ipa`。
  - 下载产物后经 `sign/sign_adhoc.py` 做 ad-hoc 签名，结构自校验通过（1180 code slots / 3 special slots）；签名 IPA `build/BiliDesk-2.0.2-bangumi-course-adhoc.ipa` 1,713,319 B，sha256 `67eff35861ee67f848fe707a4ad886ce874a9061a78fdf094f0828f0bc80485f`。
  - 说明：iOS 产物只在 Windows 做签名结构自洽校验，未在 macOS 用 `codesign` 验证，也未做真机安装复查。
