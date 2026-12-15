# BiliDesk Rust Core — Android / iOS Desk

平台无关内核（`bilidesk-core`）+ C ABI（`bilidesk-ffi`）驱动的最小可运行 Desk 端。
Android 用 Kotlin + JNI，iOS 用 Swift，两端共享同一份 Rust 源码与头文件。

## 目录

| 路径 | 内容 |
|---|---|
| `rust/` | Rust workspace（core / platform / ffi / cli）与 `include/bilidesk.h` |
| `android/` | Kotlin `MainActivity` + JNI C 桥 + Gradle 工程 |
| `ios/` | SwiftUI App + Swift 封装 + XcodeGen `project.yml` |
| `scripts/build-android-native.sh` | CI 中现编 Rust `.so` + JNI `.so` |
| `ios/scripts/build-rust-ios.sh` | CI 中现编 iOS XCFramework |
| `.github/workflows/android.yml` | `ubuntu-latest` 出 APK 并上传 artifact |
| `.github/workflows/ios.yml` | `macos-15` 出 IPA 并上传 artifact |

## 触发云端构建

1. 在 GitHub 新建仓库（例：`bilidesk-mobile`），把本目录内容推到 `main`。
2. 两个 workflow 在 `push` 与手动 `workflow_dispatch` 时触发，产物在 Actions 页的 Artifacts 下载。
3. 推送命令（在本目录执行，替换 `<OWNER>/<REPO>`）：

```bash
git init -b main
git remote add origin https://github.com/<OWNER>/<REPO>.git
git add . && git commit -m "BiliDesk Rust core: Android + iOS"
git push -u origin main
```

凭据通过 `gh auth login` 或 Personal Access Token 提供；仓库设为私有时 Actions 分钟数按账户配额计费。

## 覆盖范围

- 内核能力：BV/AV 互转、链接解析、画质档位、WBI mixin 与签名、弹幕 XML/protobuf、字幕 SRT、DASH 选轨、HTTP 客户端（view/playurl/search/danmaku/QR）。
- 最小 UI 只验证上述能力；播放、弹幕渲染、登录态持久化、下载等 Desk 完整功能不在本 Demo 内（与上游 WPF 行为保持不变）。
- 网络调用全部阻塞，Kotlin 用 `Thread`、Swift 用 `DispatchQueue.global` 切到后台线程。

## 本机已验证（Windows）

- Rust Android target 编译：`aarch64-linux-android`、`x86_64-linux-android` → ELF `.so`
- JNI 桥 14 个符号导出，arm64 / x86_64 均生成 `.so`
- Gradle `assembleDebug` / `assembleRelease` 成功；APK 内含两个 `.so`，`aapt dump badging` 正常
- `cargo test --workspace`：132 tests 通过

iOS 侧已由 GitHub Actions `macos-15` runner 构建成功并验证：`iOS Desk` run 成功产出 IPA（1,307,278B，sha256 `88c735fc1b610b5968ea835997a0bc93f408989d1a4d4317e02f78bbb0846dbe`），`BiliDesk` 为 arm64 Mach-O 3,142,752B，含 423 处 `bilidesk_` 与 Rust panic 标记，bundle `com.bilidesk.desk` 2.0.2 / MinimumOSVersion 16.0。
