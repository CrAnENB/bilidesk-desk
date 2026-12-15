# 各平台 Desk 项目适配方式

三端共用同一个 `bilidesk_ffi`（C ABI，见 `include/bilidesk.h`）或 CLI。壳只负责 UI、播放器与平台集成，网络/签名/选流/解析全部走 Rust。

## 0. 通用约定

| 项 | 规则 |
|---|---|
| 字符串 | 全部 UTF-8；`char *` 返回值由调用方用 `bilidesk_string_free` 释放；`const char *`（`bilidesk_version` / `bilidesk_last_error`）为静态或线程局部，不要释放 |
| 失败 | 返回 `NULL`（数值函数返回 `0`），同线程调用 `bilidesk_last_error()` 取 `"[code] 消息"` |
| 线程 | 所有 HTTP 调用阻塞（最长 `timeout_ms`，默认 15s）；在壳里放到后台线程/`Task.Run`/Swift `Task.detached`/GLib 线程，不要阻塞 UI 主线程 |
| 客户端句柄 | `bilidesk_client_new(api_base, passport_base, cookie, timeout_ms, wbi_img, wbi_sub)`；生产环境传 `NULL` 基础地址与密钥；空字符串等价于 `NULL`；用完 `bilidesk_client_free` |
| 版本 | `bilidesk_version()` 与上游发布号一致（当前 `2.0.2`）；ABI 只增不改，新字段以 JSON 可选字段追加 |
| Cookie | 扫码成功返回 JSON：`{"state":"success","cookie":"DedeUserID=..; SESSDATA=..; bili_jct=..","cookies":[[name,value],...]}`；把 `cookie` 写回会话并 `bilidesk_client_set_cookie` |
| 业务码 | `-1` 网络、`-2` 解析、`-400` WBI 密钥、`-403` 签名/权限、`-412` 限流（已按策略重试）、`-999` 本地输入，其余为 B 站原始 `code` |

主要 JSON 结果（字段与 `bilidesk-core` 结构体一致）：

- `view` → `VideoInfo { bvid, aid, cid, title, desc, pic, duration, pubdate, owner{mid,name,face}, stat{...}, pages[{cid,page,part,duration}] }`
- `playurl` → `PlayUrlResult { bvid, cid, quality, qualities, video_url, backup_urls, audio_url, audio_backup_urls, source("dash"|"durl"), duration_ms, last_play_ms, last_play_cid }`
- `search` → `SearchItem[] { bvid, title, author, mid, play, duration, cover, description }`
- `danmaku` → `RawDanmaku[] { time, text, mode, color }`
- `playerInfo` → `PlayerInfo { tracks[{id,lan,lan_doc,is_ai,url}], need_login }`
- `qrGenerate` → `QrCodeInfo { url, qrcode_key }`
- `qrPoll` → `QrPollResult { state, message, cookie, cookies }`

---

## 1. Windows · WPF（现有壳增量接入）

**产物**：`target/release/bilidesk_ffi.dll`、`target/release/libbilidesk_ffi.dll.a`。

接入步骤：

1. 构建：`cargo build --release -p bilidesk-ffi`（在 Windows 上使用默认 `x86_64-pc-windows-gnu` 或 `-msvc` target；`-msvc` 需 VS 链接器）。
2. 在 `BiliDesk.csproj` 中把 DLL 复制到输出目录：

   ```xml
   <ItemGroup>
     <Content Include="..\bilidesk-rs\target\release\bilidesk_ffi.dll"
              Link="bilidesk_ffi.dll" CopyToOutputDirectory="PreserveNewest" />
   </ItemGroup>
   ```

   发布（`dotnet publish` / 自包含单文件）同样要把 DLL 放在 `BiliDesk.exe` 同目录，或设 `DllImport` 解析到 `AppContext.BaseDirectory`。
3. Interop 已落进现有工程：`BiliDesk/BiliDesk/Interop/BiliDesk.Interop.cs`（29 个 P/Invoke 声明）与 `RustKernel.cs`（无副作用封装）。SDK 风格项目自动编译 `.cs`，无需改 `.csproj` 的 `Compile` 项。
4. 已接入的纯函数：`Helpers/Wbi.cs:33` 的 `MixinKey` 先调 `RustKernel.MixinKey` → `bilidesk_wbi_mixin_key`，返回空时回退原 C# 算法。两侧同一官方向量（`7cd084…` / `4932caff…` → `ea1db124af3c7062474693fa704f4ff8`）已各自测过，行为等价；缺 DLL 时零依赖照常工作。`RustKernel` 还提供 `AvToBv`/`BvToAv`/`ExtractBvid`/`SanitizeFilename`/`QualityLabel`/`WbiSignQuery`/弹幕 XML/字幕 SRT/DASH 选轨，均带 null 回退。
5. **网络层刻意不替换**：`ApiClient.GetPlayUrlAsync`（`Services/ApiClient.Playurl.cs:448`）含风控降级、设备指纹、CDN 测速、试看逻辑；`GetSubtitleCuesAsync`（`Services/ApiClient.Subtitle.cs:112`）含 DNS 换域兜底。用 Rust 同步客户端替换会回退这些外部行为，违反"不改变现有功能"约束。`BiliDeskClient` 包装类供愿意切换的端按需调用（阻塞方法需 `Task.Run`）。
6. 路径无需迁移：`bilidesk-platform` 的 Windows 解析与上游一致（`%LOCALAPPDATA%\BiliDesk\session.json`、`settings.json`、`imgcache`、`vcache`、`pcache`、`fonts`、`accounts`；配置在 `%APPDATA%\BiliDesk`），现有用户数据可直接复用。
7. 播放器：`PlayUrlResult.source == "dash"` 时仍按上游方式把 `audio_url` 作为 `input-slave`；`"durl"` 时是单个合流 MP4。`backup_urls` 可用于故障切换。

验收：`cargo test --workspace` 通过（132 tests）。用 `objdump -p target/release/bilidesk_ffi.dll` 导出 29 个 `bilidesk_*` 符号，与 `BiliDesk.Interop.cs` 的 29 个 `DllImport` 声明逐一比对，差集为空；MinGW `gcc` 已对 C 桥接与导入库完成真实链接运行。新增 `wbi_mixin_key_export_matches_core` 钉死官方向量。

**未执行**：C# 编译与 xUnit 未跑。本机 `dotnet --info` 显示 `No SDKs were found`（只有 Microsoft.NETCore.App / WindowsDesktop.App 10.0.16 运行时），无 `dotnet build` 能力。在有 .NET 10 SDK 的机器上运行：

```bash
cd F:/ai/2026-12-15-10-45-41/BiliDesk
dotnet build BiliDesk/BiliDesk.csproj -p:Platform="Any CPU"
dotnet test  BiliDesk.Tests/BiliDesk.Tests.csproj
```

测试内 `MixinKey_Rust原生实现与CSharp等价` 在 DLL 缺失时自动跳过，`MixinKey_官方向量_必须恰好32位` 始终验证回退路径。

---

## 2. macOS · AppKit / SwiftUI（新建 Desk 壳）

Rust 交叉编译不覆盖 macOS 产物，需在 macOS 主机（或 CI 的 macOS runner）构建；`adapters/macos-swift/BiliDeskBridge.swift` 未在 Windows 本机编译，仅按 C ABI 头文件对照编写。

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release -p bilidesk-ffi --target aarch64-apple-darwin
cargo build --release -p bilidesk-ffi --target x86_64-apple-darwin
lipo -create \
  target/aarch64-apple-darwin/release/libbilidesk_ffi.a \
  target/x86_64-apple-darwin/release/libbilidesk_ffi.a \
  -output bin/libbilidesk_ffi.a
```

Xcode 集成：

1. 把 `include/bilidesk.h` 加入 bridging header（或写 module map：`module BiliDeskFFI { header "bilidesk.h"; export * }`）。
2. 链接 `bin/libbilidesk_ffi.a`；Rust 静态库需要链接系统框架 `Security`、`SystemConfiguration`、`CoreFoundation`（`ureq`/TLS 传递依赖，Xcode 一般会自动带入，如报未定义符号再加 `-framework Security -framework SystemConfiguration`）。
3. 加入 `adapters/macos-swift/BiliDeskBridge.swift`。
4. App Sandbox 若启用，必须加 `com.apple.security.network.client` 以允许 outbound HTTP；下载文件写到 `~/Downloads` 时按需使用 `com.apple.security.files.downloads.read-write`。
5. 路径：`bilidesk-platform` 解析为 `~/Library/Application Support/BiliDesk`（数据/缓存）与 `~/Library/Preferences/BiliDesk`（配置），下载目录优先 `~/Downloads`。这些目录随 App Sandbox 容器落位。
6. 界面与播放：
   - SwiftUI/AppKit 负责列表、详情、弹幕渲染、字幕覆盖层；业务调用全部通过 `BiliDeskClient`。
   - 播放：`durl` 单流可直接交给 `AVPlayer`；DASH 音视频分离，`AVPlayer` 不直接支持两个远端 URL 合流，可选 `VLCKit` / `libmpv`（同样支持 `input-slave` 或双轨）或在壳内先下载再本地合流（对应上游 `DashRemuxer` 的角色，未在 Rust 内核中实现）。
   - 扫码：用 `CoreImage`/`QRCode` 渲染 `QrCodeInfo.url`，每 2 秒调用一次 `qrPollJson`，按 `state` 更新界面；`success` 时写入 Keychain/会话存储。
7. 现有 WPF 的 `session.json`/`settings.json` 结构可沿用（字段按壳需要映射）；`bilidesk-platform` 的 `save_json`/`load_json` 支持带 BOM 的文件。

---

## 3. Linux · GTK / Qt（新建 Desk 壳）

```bash
cargo build --release -p bilidesk-ffi
# 产物：target/release/libbilidesk_ffi.so 与 target/release/libbilidesk_ffi.a
cc -I include -c adapters/linux-gtk/bilidesk_gtk_bridge.c -o bridge.o
cc app.o bridge.o -L target/release -lbilidesk_ffi -Wl,-rpath,'$ORIGIN' -o bilidesk-ui
```

- 发行时把 `libbilidesk_ffi.so` 与可执行文件同目录（`$ORIGIN`）或 `/usr/lib/bilidesk/`。
- GTK4 与 Qt 都可直接 `#include "bilidesk.h"`；Qt 工程也可用 `QLibrary`/`QJsonDocument`，GTK 工程可用 `json-glib` 解析返回 JSON。`adapters/linux-gtk/bilidesk_gtk_bridge.c` 提供了一个不依赖 GLib 的最小桥接与 `BILIDESK_SMOKE_MAIN` 自测入口。
- 路径：遵循 XDG，`$XDG_DATA_HOME/BiliDesk`（默认 `~/.local/share/BiliDesk`）与 `$XDG_CONFIG_HOME/BiliDesk`（默认 `~/.config/BiliDesk`），下载到 `~/Downloads`（不存在则回落到数据目录下 `downloads`）。
- 播放：可继续用 libVLC / GStreamer；DASH 双流需要播放器支持双输入或先合流（同上）。
- 打包：Flatpak 需在 manifest 中声明网络访问；AppImage 需把 `.so` 一并打入并设置 `LD_LIBRARY_PATH` 或 `rpath`。

---

## 4. 不直接接 FFI 的壳：CLI 方式

任何语言/框架都可以直接调用 `bilidesk` 可执行文件，把 JSON 输出接入 UI：

```bash
bilidesk --cookie "$COOKIE" view BV1xx411c7mD
bilidesk --cookie "$COOKIE" playurl BV1xx411c7mD --cid 100 --qn 80
bilidesk --cookie "$COOKIE" danmaku BV1xx411c7mD --cid 100 --max 300
bilidesk --cookie "$COOKIE" subtitle BV1xx411c7mD --cid 100 --lan zh-Hans --srt
```

适合 WebView/Tauri/Electron 壳或快速原型；高并发请求建议用 FFI 复用 `BiliDeskClient` 的 Cookie 与 WBI 密钥缓存。
