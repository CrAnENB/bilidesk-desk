# 架构、行为边界与重构取舍

## 1. 上游仓库分析（`ABING1111/BiliDesk` v2.0.2）

| 维度 | 现状 |
|---|---|
| 技术栈 | C# / .NET 10（`net10.0-windows`）、WPF、WinForms 托盘、WebView2、LibVLC（`VideoLAN.LibVLC.Windows` 3.0.24，x64-only） |
| 规模 | 主工程 408 个 `.cs`（约 130,828 行）；测试 158 个 `.cs`（约 21,021 行，xUnit） |
| 分层 | `Views/`（WPF 窗口/页面/控件）、`ViewModels/`、`Services/`（网络、会话、播放、下载、诊断）、`Models/`、`Helpers/`、`Utils/` |
| 网络层 | `Services/ApiClient.*.cs` 按域拆成 20+ 个 partial 文件；`PassportService` 独立处理扫码；`CdnService` 负责多线路测速/选择 |
| 纯逻辑 | `Helpers/` 与 `Models/` 中大量无 UI 依赖的策略/解析器（WBI、清晰度、音质、ByteRange、弹幕配额、字幕、SponsorBlock、文件名、直播弹幕协议等），xUnit 测试也主要针对这些"

主要耦合问题：

- 纯逻辑与 WPF/WinForms 类型混在同一工程，无法在 macOS/Linux 复用。
- 20+ partial 的 `ApiClient` 共享会话/指纹/CDN 单例，取流、风控、UI 回调交织。
- 解析规则散落在 `Helpers/`、`Models/` 和窗口代码后置文件（如 `PlayerWindow.Subtitle.cs`）。

## 2. 重构范围

**本次迁入 Rust（行为等价，有测试）：**

- WBI 签名（mixin key、参数过滤 `!'()*`、排序拼接、MD5、`wts`/`w_rid`）
- BV/av 互转、URL 提取（bvid/uid/文章/关键词/查询参数、短链与媒体链接分类）
- 画质档位表、请求档归一化、清晰度标签、编解码优先级、DASH 选流、durl 降档判定
- 字节区间集合（合并/覆盖/连续块/下一缓存点/解析与格式化）
- 下载文件名清理与去重路径（Windows 非法字符、80 字截断、` (n)` 后缀）
- 弹幕：XML 读写、`seg.so` protobuf（`DmSegMobileReply`）解析、直播 WebSocket 协议（zlib/brotli 嵌套包、认证/心跳、8MB 与深度 4 上限）、发送文本归一化与错误文案、重连策略、线路轮换、长视频配额抽样
- 字幕：v1/v2 轨道解析与去重、`need_login`、正文解析（秒→毫秒、银行家舍入）、偏好选择、可见字幕查询、SRT 导入/导出、纯文本导出
- 下载：质量/音轨档位、默认轨道（档位→编码→码率）、音轨降级规则、文件命名标签
- SponsorBlock：响应解析、分类 CSV 过滤、按 cid 与类别选择片段
- HTTP 客户端：`nav`、`view`、`playurl`（DASH+durl）、`search`、弹幕分段/合并、`player/wbi/v2`（含 `/x/player/v2` 兜底）、字幕正文下载、扫码登录 generate/poll
- 平台适配：三系统数据/配置/下载目录、原子写、JSON 读写、系统启动器、单实例锁

**保留在 Desk 壳 / 后续阶段（不在本次 Rust 代码内）：**

- WPF/WinForms 界面、托盘、快捷键、主题与动画
- LibVLC 播放、`DashRemuxer` 本地合流、`pcache`/`vcache` 播放缓存、`input-slave`
- WebView2 登录页抓取 Cookie、二维码渲染
- 其余 API 域：评论、动态、收藏、历史、专栏、直播、番剧/season、消息、在线观看人数、video shot 等
- CDN 测速选路（`CdnService`）：当前按服务端顺序取首选 `baseUrl` + `backupUrl`

因此，这是**平台无关内核的完整重构 + 三端可接入的 ABI/CLI**，而不是把上游约 15 万行 C#（含测试）全部重写。未迁入部分仍由原 Desk 壳承担，可逐域按同一分层继续下沉到 `bilidesk-core`。

## 3. Rust 模块映射

| 上游 C# | Rust (`crates/bilidesk-core/src/`) | 关键公开项 |
|---|---|---|
| `Helpers/Wbi.cs` | `wbi.rs` | `mixin_key`、`sign_params`、`encode_param`、`md5_hex` |
| `Utils/UrlParser.cs`、`Utils/BiliLinkParser.cs`、`Models/VideoModels.cs` | `url.rs` | `av_to_bv`、`bv_to_av`、`extract_*`、`split_links`、`parse_media_link` |
| `Models/QualityPreference.cs`、`Helpers/MuxedQualityPolicy.cs` | `quality.rs` | `normalize`、`request_qn`、`select_dash_video`、`muxed_honors_request`、`playable_qualities` |
| `Helpers/ByteRangeSet.cs` | `range.rs` | `ByteRangeSet`、`try_parse_range`、`format_content_range` |
| `Helpers/FileNameUtil.cs` | `filename.rs` | `sanitize`、`unique_path` |
| `Helpers/DanmakuParser.cs`、`DanmakuXml.cs`、`DanmakuQuota.cs` | `danmaku/{xml,seg,quota}.rs` | `xml::{parse,write}`、`parse_seg_reply`、`per_segment_quota` |
| `Helpers/LiveDanmakuProtocol.cs`、`LiveDanmakuReconnectPolicy.cs`、`LiveDanmakuSendPolicy.cs`、`LiveUrlRotation.cs`、`Models/LiveDanmakuModels.cs` | `danmaku/{live,reconnect,rotation,send}.rs` | `build_packet`、`decode`、`should_give_up`、`backoff_for`、`normalize_text` |
| `Models/SubtitleModels.cs`、`Helpers/SubtitleExport.cs`、`Services/ApiClient.Subtitle.cs` | `subtitle.rs` | `parse_tracks`、`parse_body`、`pick_preferred`、`to_srt`、`parse_srt` |
| `Models/DownloadModels.cs`、`Models/AudioPreference.cs` | `download.rs` | `pick_default`、`pick_default_track`、`pick_audio`、`build_quality_label` |
| `Helpers/SponsorBlock*` / `Services/SponsorBlockService.cs` 的纯解析部分 | `sponsorblock.rs` | `parse_segments`、`select_segments` |
| `Services/ApiClient.*`、`PassportService.cs` | `api/{client,models}.rs` | `BiliClient`、`ClientConfig`、`PlayUrlResult`、`PlayerInfo`、`QrCodeInfo`、`QrPollResult` |
| `Services/AppPaths.cs`、`Helpers/AtomicFile.cs`、`Helpers/AsyncFileWriter.cs`、启动器/单实例 | `crates/bilidesk-platform/` | `AppPaths`、`atomic_write`、`open_url`、`SingleInstanceLock` |
| （新增） | `crates/bilidesk-ffi/`、`crates/bilidesk-cli/` | C ABI + JSON，参考 CLI |

依赖图：

```
bilidesk-core ──► bilidesk-ffi (cdylib/staticlib/rlib)
      │
      └──────────► bilidesk-cli ──► bilidesk-platform
```

`bilidesk-core` 不依赖 `bilidesk-platform`，可单独嵌入任意宿主。

## 4. 依赖与取舍

| 选择 | 原因 |
|---|---|
| 同步阻塞 `ureq`，不引入 tokio | 三端壳各自有 UI 线程/调度模型；调用方把 FFI 调用放后台线程即可，核心保持简单、体积小、可静态链接 |
| C ABI 以 UTF-8 JSON 为返回值，而不是大量 `repr(C)` 结构体 | 三端语言（C#/Swift/C）解析 JSON 都成熟；新增字段不破坏 ABI；`bilidesk_last_error()` + 错误码统一传递失败；句柄 `BiliDeskClient` 管理 Cookie/WBI 状态 |
| 错误枚举保留业务码 | 与 C# 客户端约定一致：`Network=-1`、`Parse=-2`、`WbiKeyUnavailable=-400`、`Api{code,message}`、`Io/InvalidInput=-999`，调用方可直接按 `-403/-412/-101` 做既有分支 |
| 手写 protobuf 读取器 | `seg.so` 只用到少量字段，避免引入 protobuf 代码生成链；保留 8MB 解压上限与 4 层嵌套上限 |
| 无额外异步/日志/配置框架 | 核心只做纯逻辑与 HTTP，日志和设置存储由壳/平台层负责；`AppPaths` 仅解析路径 |
| Rust edition 2021，MSRV 1.85+ | `is_none_or` 等标准库 API 需要 1.82+；本机 1.100.1 验证 |

## 5. 关键外部行为与兼容规则

- **UA**：固定纯 Chrome UA，不含 `Edg/`（避免 `-352` 风控）；Accept / Accept-Language / Referer 与上游一致。
- **WBI**：`mixin_key` 32 字符；参数值先过滤 `!'()*` 再 percent-encode；`wts`+`w_rid` 参与签名；签名请求返回 `-403` 时清空密钥、重新 `nav` 并只重试一次；仍 `-403` 直接返回，不循环。
- **限流 `-412`**：默认最多重试 2 次，退避 `1500ms × 剩余次数`；耗尽后返回中文提示 `当前网络请求过于频繁(B站限流), 请稍候再试`。
- **非 JSON**：返回 `-2` 解析错误，错误信息携带 HTTP 状态与前 200 字节，便于识别风控页。
- **playurl**：`qn=0` 自动 → 请求 `120`；优先 DASH，`fnval` 由音质开关决定 `4048/16`；同档优先 HEVC（`hev/hvc` > `av01` > `avc`）；`125/126/127`（HDR/杜比视界/8K）不进入可选列表，但当整条视频只有这些流时仍兜底选一条；无 DASH 时回退 `durl` 首段并如实报告实际 `quality`。
- **音轨**：`dash.audio`、`dash.dolby.audio`、`dash.flac.audio` 统一收集；`flac.audio` 是对象、`dolby.audio` 是数组，两种形态都接受；`flac.display=false` 忽略 FLAC；自动档 `HiRes > Dolby > 192K > 132K > 64K`。
- **弹幕**：`304` / `Bili-Status-Code: -304` 是正常“该 6 分钟窗口无弹幕”，返回空；JSON 响应为业务错误；`danmaku()` 按 360 秒分段，最多 120 段，仅对非空段按配额抽样后按时间排序。
- **字幕**：`subtitle_url` 优先，`subtitle_url_v2` 仅在是一合法 URL 时兜底；`//` 补 `https:`；按 `(id,url)` 去重；`player/wbi/v2` 返回 `-403/-400` 时回退未签名 `/x/player/v2`；SRT 时间进位按整数毫秒，文本统一 CRLF。
- **扫码登录**：`generate` 非 0 顶层码返回 `Api` 错误；`poll` 的 `data.code` 映射 `0/86090/86038/86101` → `Success/Scanned/Expired/Waiting`，未知状态 → `Failed`；网络/解析失败按 `Waiting` 处理，避免误判已展示二维码；成功时优先 `Set-Cookie`，`data.url` query 仅补充凭据名（`DedeUserID`、`SESSDATA`、`bili_jct` 等），不会把 `gourl` 拼进 Cookie 头。
- **路径布局**：Windows 与上游一致（`%LOCALAPPDATA%\BiliDesk` 下的 `imgcache/vcache/pcache/fonts/accounts/session.json/settings.json/errors.txt`，配置在 `%APPDATA%\BiliDesk`）；macOS 用 `~/Library/Application Support/BiliDesk` 与 `~/Library/Preferences/BiliDesk`；Linux 遵循 `XDG_DATA_HOME` / `XDG_CONFIG_HOME`。

已知有意的细微差异：

1. `pick_audio_urls` 以服务端实际返回的节点为准：即使请求 `fnval=16`，只要响应里带了 `flac/dolby` 也会参与选轨（上游在开关关闭时会忽略这两个节点）。服务端通常不会在 `fnval=16` 下返回它们。
2. 上游 `CollectUrlQuery` 会保留 `gourl` 到字典里（后续只消费已知 Cookie 名称）；Rust 的 `QrPollResult.cookies` 仅保留凭据名。
3. `CdnService` 测速选路未迁移，当前取候选首条。

## 6. 测试与验证

| 范围 | 测试 | 说明 |
|---|---|---|
| `bilidesk-core` 单元 | 98 | 各模块官方向量、边界值、解析/格式化/策略 |
| `bilidesk-core` 集成 | 19 | `tests/api_mock.rs` 本地 `TcpListener` 模拟 HTTP：签名校验、`-403/-412` 重试与上限、durl 回退、非 JSON、弹幕 304/JSON/protobuf 与配额、字幕与回退、扫码各状态与 Cookie 过滤 |
| `bilidesk-platform` | 9 | 三系统路径解析、目录创建、原子写、JSON、单实例锁、启动命令 |
| `bilidesk-ffi` | 5 | C ABI 错误通道、WBI 签名、XML/JSON/protobuf 往返、字幕 SRT、SponsorBlock、空客户端 |
| C ABI 实际链接 | 1 | `gcc` 编译 `adapters/linux-gtk/bilidesk_gtk_bridge.c`，链接 `libbilidesk_ffi.dll.a` 并运行 |

复现命令：

```bash
export PATH="/f/Langs/rust/bin:/c/toolchain/mingw64/bin:$PATH"
cargo test --workspace
/c/toolchain/mingw64/bin/gcc.exe -std=c11 -Wall -Wextra -I include -DBILIDESK_SMOKE_MAIN \
  adapters/linux-gtk/bilidesk_gtk_bridge.c target/debug/libbilidesk_ffi.dll.a -o target/bridge-smoke.exe
PATH="$PWD/target/debug:$PATH" ./target/bridge-smoke.exe
```
