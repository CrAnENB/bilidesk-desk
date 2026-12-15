# BiliDesk Rust 重构（bilidesk-rs）

`ABING1111/BiliDesk`（C# / WPF / .NET 10 / LibVLC，GPL-3.0，v2.0.2）的平台无关核心已移植为 Rust workspace，并通过 C ABI（`bilidesk-ffi`）与 CLI（`bilidesk-cli`）供 Windows / macOS / Linux 三端 Desk 壳复用。

## 目录

```
bilidesk-rs/
├─ crates/
│  ├─ bilidesk-core/     纯逻辑与 HTTP 客户端（无 UI 依赖）
│  ├─ bilidesk-platform/ 各系统路径、原子写、启动器、单实例锁
│  ├─ bilidesk-ffi/      C ABI（cdylib + staticlib + rlib）
│  └─ bilidesk-cli/      参考前端 / 调试工具（二进制名 bilidesk）
├─ include/bilidesk.h    C ABI 头文件
├─ adapters/             WPF(C#)、macOS(Swift)、Linux(C/GTK/Qt) 接入封装
└─ docs/                 架构、行为边界、平台适配与构建说明
```

## 构建与测试

工具链：Rust 1.85+（本机验证 1.100.1）、MinGW-w64 链接器（Windows GNU target）。

```bash
# Windows（Git Bash）：Rust 与 MinGW 加入 PATH
export PATH="/f/Langs/rust/bin:/c/toolchain/mingw64/bin:$PATH"

cargo build --workspace
cargo test  --workspace          # 132 个测试：core 98+19、platform 9、ffi 6
cargo build --release -p bilidesk-ffi -p bilidesk-cli
```

产物：

| 文件 | 用途 |
|---|---|
| `target/release/bilidesk.exe` | CLI / 脚本调用 |
| `target/release/bilidesk_ffi.dll` + `libbilidesk_ffi.dll.a` | Windows WPF P/Invoke |
| `target/release/libbilidesk_ffi.so` | Linux GTK/Qt |
| `target/release/libbilidesk_ffi.a` | macOS 静态链接 / 其他 |

macOS 需在 macOS 主机上构建（`aarch64-apple-darwin` / `x86_64-apple-darwin`，再 `lipo`）；Linux 需在 Linux 上构建。

## CLI 用法

```bash
bilidesk version
bilidesk parse "https://www.bilibili.com/video/BV17x411w7KC?p=1"
bilidesk quality 80
bilidesk --cookie "SESSDATA=...; bili_jct=..." view BV1xx411c7mD
bilidesk --cookie "..." playurl BV1xx411c7mD --qn 80 --hq-audio
bilidesk --cookie "..." danmaku BV1xx411c7mD --max 200 --xml
bilidesk --cookie "..." subtitle BV1xx411c7mD --lan zh-Hans --srt
bilidesk qr-generate
bilidesk qr-poll <qrcode_key>
bilidesk paths
```

全局选项：`--cookie`、`--api-base`、`--passport-base`、`--wbi-img`、`--wbi-sub`、`--timeout-ms`。
错误以 `错误[code]: 消息` 打到 stderr，退出码 1；业务码与 C# 客户端一致（`-1` 网络、`-2` 解析、`-403` 签名/权限、`-412` 限流、`-400` WBI 密钥、`-999` 本地输入）。

## 文档

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)：上游分析、模块映射、依赖、行为边界、关键设计取舍、测试矩阵。
- [docs/PLATFORM-ADAPTERS.md](docs/PLATFORM-ADAPTERS.md)：Windows WPF / macOS AppKit·SwiftUI / Linux GTK·Qt 的接入步骤、ABI 约定与打包方式。
