# HyperConnect AI (小米互联服务) — Linux x64 移植版

本目录是将 Windows 安装包 `/home/Noah/Desktop/HyperConnect_AI.exe`（小米互联服务 `2.0.5.610` / Electron `40.2.1`）移植至 Linux x64 的完整可运行版本。

## 快速启动

```bash
./launch.sh
```

如需添加到系统应用菜单（桌面启动器）：

```bash
./install-desktop.sh
```

或直接运行主程序：

```bash
./HyperConnect_AI/hyperConnect
```

## 移植细节

1. **提取原始安装包**：解析 `HyperConnect_AI.exe` 的 Timi Setup (`TS\x00\x00`) 覆盖层 JSON 清单及内嵌 7z 负载（`main.7z`），提取 `resources/app.asar`、`resources/SKILLs`、`resources/libs`、`resources/otel-viewer`、`resources/tray`、`Channel.ini` 及应用图标（`256x256.png`）。
2. **Linux 运行时替换**：使用 Linux x64 版 Electron `40.2.1`（Chromium 144 / Node 24.11.1 / ABI 143）替换 Windows PE 可执行文件与 DLL。
3. **原生 Node 扩展重建/替换**：
   - `better-sqlite3@12.11.1`：替换为 Linux x64 Electron ABI 143 原生模块 `better_sqlite3.node`。
   - `keytar@7.9.0`：替换为 Linux x64 N-API v3 原生模块 `keytar.node`（对接 `libsecret`）。
   - `sharp@0.33.5`（主程序）与 `sharp@0.34.5`（`SKILLs/pptx`）：替换为 `@img/sharp-linux-x64` 与 `@img/sharp-libvips-linux-x64`。
4. **命令行与资源适配**：
   - 使用系统 `/usr/bin/rg` 提供 `resources/ripgrep/x64-linux/rg` 与 `app.asar.unpacked/dist-electron/vendor/ripgrep/x64-linux/rg`。
   - Python / Git 在 Linux 上直接使用系统 `python3` 与 `git`（原程序已内置非 Windows 路径分支）。
   - 修复 `dist-electron/quickLock.js` 中在 Chromium 144 上会导致 GPU 进程退出的 `--use-gl=egl` 参数。
   - 提取 Windows PE 内嵌的 `256x256.png` 图标至 `resources/icons/png/256x256.png` 供通知与窗口图标解析器使用。
5. **小米互传与互联 Linux 原生守护进程（`continuity-runtime-linux`）**：
   - 使用 Rust 实现 Linux 原生 `continuity-runtime` 宿主机程序 `resources/native-interconnect/linux/mi-continuity-linux`（与主进程通过 `/run/user/$UID/miclaw-interconnect-generic.sock` JSON-RPC 2.0 通信）。
   - 支持小米账号服务令牌同步、`miconnect` 证书自动签发/续期（保存于 `~/.local/share/hyperconnect-continuity/`）、局域网 `_lyra-mdns._udp.local` 设备发现、Lyra ECDH/ECDSA 双向认证及 `miLyraShareTransfer` 双向文件收发（接收文件自动新建并保存至 `~/Downloads/HyperConnect`）。
   - 支持 `universalClipboard` 跨设备剪贴板（Linux 端支持文字、截图/图片及 X11 文件管理器复制文件共享给手机，手机文本可同步回 Linux 剪贴板）。
   - 内置开源 `scrcpy 5.0.1` + `adb`（位于 `resources/native-interconnect/linux/scrcpy/`），在连接 USB/无线 ADB 调试后，点击「设备互联 -> 妙享桌面」或「最近应用」可直接拉起手机镜像与独立应用窗口并支持键鼠控制。

## 平台支持说明

- **可正常运行**：Electron 主窗口与渲染界面、小米账号 SSO 登录、**小米互传（局域网设备发现与双向文件收发）**、**跨设备剪贴板**、**设备互联与基于 `scrcpy` 的屏幕镜像/独立应用窗（需 USB/无线 ADB）**、本地 SQLite 存储、系统钥匙串（`libsecret`）、AI 对话与 Agent 引擎（含 Linux Sandbox/Executor）、内置 SKILLs（`docx`/`xlsx`/`pptx`/`pdf`/`web-search`/`playwright` 等）、MCP 客户端、桌面通知（`libnotify`/`notify-send`）、系统托盘。
- **Windows 专有闭源组件（Linux 下不支持/自动跳过）**：
  - 小米私有免 ADB 无线投屏 / 热点通信共享 / 厂商蓝牙驱动（`MiScreenShare.exe`、`micont_service.exe`、`MiDropShellExt.dll`、`QcBtWrapper.dll`）
  - `aisearch`（`aisearch.exe`、`AISearchSDK.dll` 本地文件语义检索服务）
  - Windows OTA 在线更新（`Unsupported platform: linux`，启动时安全捕获跳过）
