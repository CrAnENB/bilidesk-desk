# BiliDesk Mobile

一句话：**一个用 Rust 做内核、安卓和苹果手机都能装的 B 站客户端**，两端共用同一套核心代码。

给谁用：想在手机上看 B 站视频、弹幕、番剧和课程合集，又想看一个"内核跨平台"真实工程长什么样的人。
能干嘛：搜视频、看详情、选画质、看弹幕、扫码登录、追番剧、看 UP 主课程合集——点进去就能一路播到尾。

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Android](https://img.shields.io/badge/Android-3DDC84?style=flat-square&logo=android&logoColor=white)
![iOS](https://img.shields.io/badge/iOS-000000?style=flat-square&logo=apple&logoColor=white)
![GitHub Actions](https://img.shields.io/badge/GitHub%20Actions-2088FF?style=flat-square&logo=githubactions&logoColor=white)

平台无关内核（`bilidesk-core`）+ C ABI（`bilidesk-ffi`）驱动的 B 站客户端。
Android 用 Kotlin + JNI + ExoPlayer，iOS 用 SwiftUI + AVPlayer，两端共享同一份 Rust 源码与头文件。

## 目录

| 路径 | 内容 |
|---|---|
| `rust/` | Rust workspace（core / platform / ffi / cli）与 `include/bilidesk.h` |
| `android/` | Kotlin `MainActivity` + JNI C 桥 + Gradle 工程 |
| `ios/` | SwiftUI App + Swift 封装 + XcodeGen `project.yml` |
| `scripts/build-android-native.sh` | CI 中现编 Rust `.so` + JNI `.so` |
| `ios/scripts/build-rust-ios.sh` | CI 中现编 iOS XCFramework |
| `config.example.env` | 可选环境配置示例（都有默认值） |
| `docs/BANGUMI_AND_COURSE.md` | 番剧 / 课程接口接入方案、字段口径与实测记录 |
| `.github/workflows/android.yml` | `ubuntu-latest` 出 APK 并上传 artifact |
| `.github/workflows/ios.yml` | `macos-15` 出 IPA 并上传 artifact |

## 仓库与云端构建

仓库地址：https://github.com/CrAnENB/bilidesk-desk，默认分支 `bilidesk-mobile-ci`。

两个 workflow 在 `push` 与手动 `workflow_dispatch` 时触发，产物在 Actions 页的 Artifacts 下载：

| workflow | runner | 产物 |
|---|---|---|
| `.github/workflows/android.yml` | `ubuntu-latest` | arm64 / x86_64 Debug APK |
| `.github/workflows/ios.yml` | `macos-15` | 未签名 IPA |

本地克隆后推送：

```bash
git clone https://github.com/CrAnENB/bilidesk-desk.git
cd bilidesk-desk
git add . && git commit -m "your change"
git push origin bilidesk-mobile-ci
```

## 客户端功能

- 首页：关键词搜索（视频卡片：封面/标题/UP 主/播放量/时长）、粘贴 BV 号或视频链接直达、热门词、最近搜索。
- 详情页：封面、标题、UP 主、播放/弹幕/点赞/投币/收藏统计、分 P 选择、简介展开、复制链接、浏览器打开。
- 播放器：原生播放（iOS AVPlayer 经 `AVAssetResourceLoader` 代理注入 Referer/UA/Cookie；Android ExoPlayer 用 `DefaultHttpDataSource` 同款请求头），画质切换、进度拖动（iOS）、弹幕开关。
- 弹幕：拉取核心弹幕接口（最多 1200 条）并做滚动/顶部/底部轨道渲染。
- 登录：B 站扫码登录（二维码生成 + 轮询），凭据分别存 iOS Keychain / Android SharedPreferences，登录后解锁更高画质。
- 取流：新增 `playurl_muxed`（`fnval=1`，单条带音轨 MP4，`durl`）与 FFI 导出 `bilidesk_client_playurl_muxed_json`，供 App 内播放器直接播放；原 DASH 接口保持不变。
- 网络调用全部阻塞，Kotlin 用 `Thread`、Swift 用专用串行队列切到后台线程。
- 番剧：PGC 列表、详情选集、按 `bvid`+`cid` 取流播放；付费/大会员内容按登录账号权限走。
- 课程：UP 主 UGC 视频合集，按分组展开选集、取流播放（不是 B 站课堂）。
- 首页入口：Android 顶部「番剧」「课程」按钮；iOS 顶部两张卡片。进入后按列表 → 详情 → 选集 → 播放器走完整链路。
- 接口端点、参数、字段坑、CLI/FFI 用法、界面入口与真实接口验证见 [docs/BANGUMI_AND_COURSE.md](docs/BANGUMI_AND_COURSE.md)。

## 本机已验证（Windows）

- Rust Android target 编译：`aarch64-linux-android`、`x86_64-linux-android` → ELF `.so`
- JNI 桥 18 个符号导出，arm64 / x86_64 均生成 `.so`
- Gradle `assembleDebug` / `assembleRelease` 成功；APK 内含两个 `.so`，`aapt dump badging` 正常
- `cargo test --workspace`：144 tests 通过（含番剧/课程解析 7 项 + HTTP mock 6 项）
- 真实接口：番剧 `ss28747` 325 集、课程 `BV1UbmgBFExH` 9 集 2 分组、两处分集均成功取到播放地址
- 番剧/课程界面提交后 iOS Actions run `49562150940` 成功；Android `assembleDebug` 成功（产物哈希见接入文档）

iOS 侧已由 GitHub Actions `macos-15` runner 构建成功并验证：`iOS Desk` run 成功产出 IPA（1,307,278B，sha256 `88c735fc1b610b5968ea835997a0bc93f408989d1a4d4317e02f78bbb0846dbe`），`BiliDesk` 为 arm64 Mach-O 3,142,752B，含 423 处 `bilidesk_` 与 Rust panic 标记，bundle `com.bilidesk.desk` 2.0.2 / MinimumOSVersion 16.0。
