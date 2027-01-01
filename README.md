![小米互联服务 Linux 版封面，展示 HyperConnect 设备工作台和小米手机](./docs/images/cover.png)

# 小米互联服务 Linux 版

HyperConnect Continuity for Linux 是小米互联服务的**非官方社区移植版**，支持 **x86_64** 和 **ARM64**。你可以在电脑和小米手机之间互传文件、同步剪贴板，也可以在 Linux 桌面上用独立窗口打开手机相册、笔记等应用。

**[下载安装包](https://github.com/Noah0932/hyperconnect-linux/releases)** · [国内镜像（CNB）](https://cnb.cool/noah0932/hyperconnect-linux/-/releases) · [软件源](https://noah0932.github.io/hyperconnect-linux/) · [使用指南](./USAGE.md) · [常见问题](./USAGE.md#八常见问题排查faq) · [反馈问题](https://github.com/Noah0932/hyperconnect-linux/issues)

## 快速开始

1. 运行 `uname -m` 查看电脑架构，选择[通过包管理器安装](#通过包管理器安装)或[手动下载安装包](#安装包与便携版)。安装系统包后，从应用菜单打开**小米互联服务**，或在终端运行 `hyperconnect-ai`。
2. 让电脑和手机接入**同一局域网**，并登录**同一小米账号**。在手机的「设置 → 更多连接」或「设备互联」中开启小米互传和跨设备剪贴板。
3. 在手机相册中选一张照片，点击**分享 → 小米互传 → 我的 Linux**。接收完成后，默认可在电脑下载目录的 `HyperConnect` 文件夹中找到照片。

> **互传和剪贴板无需 ADB 配对。** 看到「局域网连接（投屏未配对）」时，就可以使用这两项功能。要使用妙享桌面或独立应用窗口，请先[完成投屏授权](#手机端设置与使用指南)。ARM64 电脑还需安装系统版 `adb` 和 `scrcpy`。

## 核心特性

| 功能 | 使用方法 |
| --- | --- |
| [小米互传](./USAGE.md#五使用小米互传双向文件收发) | 把电脑上的文件或文件夹拖到手机工作台即可发送。可在「设置 → 设备互联 → 小米互传」中更改接收文件夹。 |
| [跨设备剪贴板](./USAGE.md#六使用跨设备剪贴板) | 在一端复制文字或图片，在另一端粘贴。也可以从 Linux 文件管理器复制文件，粘贴到支持文件粘贴的手机应用中。 |
| [妙享桌面与最近应用](./USAGE.md#四使用妙享桌面与最近应用) | 镜像整个手机屏幕，或把相册、笔记等应用分别放在独立窗口中。支持 USB 直连和无线投屏，无线投屏可选高清或流畅模式。 |
| [小米云服务](./USAGE.md#七云服务超级小爱与米家联动) | 浏览云相册、编辑云笔记，或查看同一账号下设备的位置与在线状态。 |
| [超级小爱与米家](./USAGE.md#七云服务超级小爱与米家联动) | 在对话中引用本地文件，在设置中选择允许助手访问的米家家庭。 |

[界面预览](#界面预览) · [安装方式](#安装方式) · [投屏设置](#手机端设置与使用指南) · [兼容性](#兼容性与已知限制) · [日志目录](#运行时数据与日志目录) · [架构概览](#架构概览) · [源码构建](#从源码构建) · [许可协议](#许可协议与免责声明)

## 界面预览

<table>
  <tr>
    <td align="center" width="50%">
      <img src="./docs/images/mirrored-windows.jpg" alt="Linux 桌面多窗口投屏实景" width="100%" />
      <br />
      <sub><b>多窗口妙享桌面：</b>整屏镜像与「笔记」「相册」单应用独立虚拟屏同屏运行</sub>
    </td>
    <td align="center" width="50%">
      <img src="./docs/images/device-workbench.png" alt="手机工作台与妙享桌面" width="100%" />
      <br />
      <sub><b>手机工作台：</b>无线高清/流畅一键切换、妙享桌面与单应用独立窗口入口</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="./docs/images/wireless-pair-modal.png" alt="应用内无线 ADB 配对弹窗" width="100%" />
      <br />
      <sub><b>无线调试配对：</b>无需外部依赖的应用内配对码输入与局域网 IP 探测弹窗</sub>
    </td>
    <td align="center" width="50%">
      <img src="./docs/images/settings-interconnect.png" alt="设备互联设置页面" width="100%" />
      <br />
      <sub><b>设备互联设置：</b>跨设备剪贴板、互传接收目录、隐藏标题栏与无线投屏模式</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="./docs/images/file-transfer.png" alt="小米互传设备发现页面" width="100%" />
      <br />
      <sub><b>小米互传：</b>局域网 mDNS 设备发现与双向文件收发面板</sub>
    </td>
    <td align="center" width="50%">
      <img src="./docs/images/cloud-album.png" alt="小米云服务相册" width="100%" />
      <br />
      <sub><b>云服务 · 相册：</b>浏览与筛选云端照片、相册、视频及传输队列</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="./docs/images/cloud-notes.jpg" alt="小米云服务笔记与笔记助手" width="100%" />
      <br />
      <sub><b>云服务 · 笔记：</b>富文本云笔记浏览编辑与右侧 AI 笔记助手</sub>
    </td>
    <td align="center" width="50%">
      <img src="./docs/images/cloud-find-device.jpg" alt="小米云服务查找设备" width="100%" />
      <br />
      <sub><b>云服务 · 查找设备：</b>实时查看同账号下手机与穿戴设备在线状态及定位</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="./docs/images/super-xiaoai.jpg" alt="超级小爱对话窗口" width="100%" />
      <br />
      <sub><b>超级小爱：</b>AI 对话、本地文件接入与技能调用</sub>
    </td>
    <td align="center" width="50%">
      <img src="./docs/images/settings-mijia.png" alt="米家家庭访问设置" width="100%" />
      <br />
      <sub><b>米家联动设置：</b>勾选授权 AI 助手访问的米家家庭列表</sub>
    </td>
  </tr>
</table>

---

## 安装方式

### 通过包管理器安装

可在[软件源汇总页](https://noah0932.github.io/hyperconnect-linux/)查看各发行版的配置，或使用 [Homebrew Tap](https://github.com/Noah0932/homebrew-tap)。

- **Debian / Ubuntu / Deepin / Mint（APT 源）**：
  ```bash
  curl -fsSL https://noah0932.github.io/hyperconnect-linux/hyperconnect-ai.gpg \
    | sudo tee /usr/share/keyrings/hyperconnect-ai.gpg >/dev/null
  echo "deb [signed-by=/usr/share/keyrings/hyperconnect-ai.gpg] https://github.com/Noah0932/hyperconnect-linux/releases/latest/download/ ./" \
    | sudo tee /etc/apt/sources.list.d/hyperconnect-ai.list
  sudo apt update && sudo apt install hyperconnect-ai
  ```
- **Fedora / RHEL（DNF 源）**：
  ```bash
  sudo curl -fsSL https://noah0932.github.io/hyperconnect-linux/rpm/hyperconnect-ai.repo \
    -o /etc/yum.repos.d/hyperconnect-ai.repo
  sudo dnf install hyperconnect-ai
  ```
- **Arch Linux / Manjaro / Arch ARM（Pacman 源）**：
  在 `/etc/pacman.conf` 末尾添加对应架构仓库（`aarch64` 请将 `x86_64` 替换为 `aarch64`；国内网络也可将 `Server` 改为 `https://cnb.cool/noah0932/hyperconnect-linux/-/releases/download/v2.0.5.610`）：
  ```ini
  [hyperconnect-ai-x86_64]
  SigLevel = Optional TrustAll
  Server = https://github.com/Noah0932/hyperconnect-linux/releases/latest/download
  ```
  以下命令会同步软件源、升级系统并安装应用。
  ```bash
  sudo pacman -Syu hyperconnect-ai
  ```
  > 注：`packaging/aur-bin/` 中也提供了 `hyperconnect-ai-bin` 的 `PKGBUILD` 与 `.SRCINFO`（本地可执行 `cd packaging/aur-bin && makepkg -si` 安装）。
- **Homebrew（Linuxbrew）**：
  ```bash
  brew tap Noah0932/tap
  brew install hyperconnect-ai
  ```

### 安装包与便携版

从 [GitHub Releases](https://github.com/Noah0932/hyperconnect-linux/releases) 或 [CNB 国内镜像](https://cnb.cool/noah0932/hyperconnect-linux/-/releases) 下载对应文件。以下命令以 `2.0.5.610` 为例，请在下载目录中执行，并按实际文件名替换版本号和架构。

| `uname -m` | Debian / Ubuntu | RPM / Arch / AppImage | 便携压缩包 |
| --- | --- | --- | --- |
| `x86_64` | `amd64` | `x86_64` | `linux-x64` |
| `aarch64` | `arm64` | `aarch64` | `linux-arm64` |

- **Debian / Ubuntu / Deepin / Mint (`.deb`)**：
  ```bash
  sudo apt install ./hyperconnect-ai_2.0.5.610_amd64.deb      # x86_64
  # sudo apt install ./hyperconnect-ai_2.0.5.610_arm64.deb    # ARM64
  hyperconnect-ai
  ```
- **Fedora / RHEL / openSUSE (`.rpm`)**：
  ```bash
  sudo dnf install ./hyperconnect-ai-2.0.5.610-1.x86_64.rpm   # x86_64（openSUSE 用 zypper install）
  # sudo dnf install ./hyperconnect-ai-2.0.5.610-1.aarch64.rpm # ARM64
  hyperconnect-ai
  ```
- **Arch Linux / Manjaro / Arch ARM (`.pkg.tar.zst`)**：
  ```bash
  sudo pacman -U ./hyperconnect-ai-2.0.5.610-1-x86_64.pkg.tar.zst   # x86_64
  # sudo pacman -U ./hyperconnect-ai-2.0.5.610-1-aarch64.pkg.tar.zst # ARM64
  hyperconnect-ai
  ```
- **跨发行版单文件 (`.AppImage`)**：
  ```bash
  chmod +x HyperConnect_AI-2.0.5.610-x86_64.AppImage          # ARM64 为 *-aarch64.AppImage
  ./HyperConnect_AI-2.0.5.610-x86_64.AppImage
  ```
- **通用便携压缩包 (`.tar.gz`)**：
  ```bash
  tar -xzf hyperconnect-ai-2.0.5.610-linux-x64.tar.gz         # ARM64 为 *-linux-arm64.tar.gz
  cd hyperconnect-ai-2.0.5.610-linux-x64
  ./launch.sh          # 可选：./install-desktop.sh 创建桌面图标
  ```

> **ARM64（aarch64）投屏与 GLIBC 提示**：
> - ARM64 版使用系统提供的 `scrcpy` 和 `adb` 投屏。Debian / Ubuntu 可运行 `sudo apt install scrcpy adb`，Fedora 可运行 `sudo dnf install scrcpy android-tools`，Arch ARM 可运行 `sudo pacman -S scrcpy android-tools`。
> - 在 X11/XWayland 会话下，系统 SDL2 需要包含 `x11` 后端。[issue #9](https://github.com/Noah0932/hyperconnect-linux/issues/9) 报告的麒麟 V10 SP1 环境只有 `wayland` 和 `dummy`。守护进程会检查 scrcpy 实际链接的 SDL2，纯 Wayland 会话仍可使用 Wayland 后端。
> - **GLIBC 基线**。本地核验的 2.0.5.610 ARM64 deb 中，主程序要求 GLIBC 2.25，`better_sqlite3.node` 和 `mi-continuity-linux` 均要求 2.34。原 SQLite 模块还要求 `GLIBCXX_3.4.29`。在 glibc 2.31 系统上请使用重编的兼容包，或按[兼容构建步骤](#3-为-glibc-231-构建兼容组件)重新打包。

系统包（`.deb` / `.rpm` / `.pkg.tar.zst`）安装完成后：
- 系统应用菜单会自动添加「**小米互联服务 (HyperConnect AI)**」入口（`/usr/share/applications/hyperconnect-ai.desktop`）；
- 程序安装在 `/opt/hyperconnect-ai/`（启动器 `tools/hyperconnect-launcher.sh` 按脚本真实路径解析 `APP_DIR`，支持任意目录解包/用户级安装）；
- 启动器用 `ldd` 预检 SQLite 和所选守护进程的动态库。无 DRM 节点且存在 `DISPLAY` 时自动添加 `--ozone-platform=x11`，显式指定的平台优先。deb 中的 `chrome-sandbox` 属于 `root:root`，权限为 `4755`。用户自行解包时，若辅助程序权限不符合要求，启动器仅禁用 setuid 辅助程序，系统需支持非特权用户命名空间。

---

## 手机端设置与使用指南

### 1. 首次开启妙享桌面 / 应用窗口（无线 ADB 配对）

Linux 版通过 `adb` 和 `scrcpy` 投屏。首次使用无线投屏时，按下列步骤配对。

1. 在手机上打开「设置 → 我的设备 → 全部参数与信息」，连续点击「OS 版本」直至启用开发者选项。
2. 进入「更多设置 → 开发者选项」，开启「USB 调试」和「无线调试」。
3. 在电脑上点击**扫码添加**，打开配对窗口。手机无需扫码，进入「无线调试 → 使用配对码配对设备」即可。
4. 在电脑上输入手机配对页显示的 `IP:端口` 和 **6 位配对码**。设备状态显示「投屏已就绪」后，点击「妙享桌面」打开整屏镜像，或点击应用图标打开独立窗口。

如果只想通过 **USB 直连**，开启「USB 调试」后用数据线连接电脑，在手机上允许这台电脑调试即可。需要更精确的鼠标控制时，可在开发者选项中开启「USB 调试（安全设置）」。未开启时，程序使用 UHID 物理鼠标模式（`-M`）。

如果局域网内搜不到手机，可以在「扫码添加」的第一栏只输入手机的局域网 IP 进行定向探测。配对窗口和连接状态示例见[连接设备与无线 ADB 配对](./USAGE.md#三连接设备与无线-adb-配对)。

### 2. 无线投屏模式切换（高清 / 流畅）

在手机工作台的「妙享桌面」卡片右上角，或「设置 → 设备互联 → 妙享桌面」中切换无线模式。应用会保存选择，**重新打开投屏窗口后生效**。

| 模式 | 画面长边上限 | 视频码率 | 音频缓冲 | 适用场景 |
| --- | --- | --- | --- | --- |
| 无线高清（默认） | 2400 px | 6 Mbps | 60 ms | Wi-Fi 信号良好，阅读文字或查看照片 |
| 无线流畅 | 1600 px | 3 Mbps | 80 ms | Wi-Fi 不稳定，投屏时频繁卡顿 |
| USB 有线（自动识别） | 原生分辨率 | 12 Mbps | 30 ms | 使用数据线连接，减少操作延迟 |

三种模式的帧率上限均为 60 fps。Android 10 及以上设备无线投屏时使用 H.265。独立应用窗口会根据手机的显示密度调整 DPI，保留顶部状态栏。

### 3. 投屏中文输入法切换

投屏默认使用 `-K` 模拟物理键盘，独立应用窗口还会启用 `--display-ime-policy=local`。

- 在投屏窗口内输入时，使用**手机端当前输入法**的实体键盘中英文切换快捷键（常见为 **`Shift`** 或 **`Ctrl + Space`**，视手机输入法设置而定）即可切换中英文。
- 如果候选词条未弹出，请在手机对应输入法设置中打开「外接硬件键盘候选栏显示」。

---

## 兼容性与已知限制

- **已支持功能**：Electron 主界面、小米账号登录、小米互传双向收发、跨设备剪贴板、基于 `scrcpy` 的妙享桌面与最近应用独立窗口（含高清/流畅切换）、应用内无线 ADB 配对面板、AI 对话与 SKILLs / MCP 客户端、系统托盘与桌面通知。
- **剪贴板兼容性**。支持 `ext-data-control-v1` 或 `wlr-data-control-unstable-v1` 的桌面可使用原生 Wayland 剪贴板。协议不可用时，程序会尝试通过 X11 / XWayland 同步。
- **不包含的 Windows 专有闭源模块**：
  - 小米私有免 ADB 无线投屏/热点共享驱动（`MiScreenShare.exe`、`micont_service.exe`、`MiDropShellExt.dll`、`QcBtWrapper.dll`）；
  - Windows 本地文件语义检索服务（`aisearch.exe`、`AISearchSDK.dll`）；
  - Windows 在线自动更新。
- **已知行为说明**：
  - **「扫码添加」相机扫描二维码**：官方相机扫码依赖云端互联专属鉴权，Linux 端请直接点击「扫码添加」使用应用内配对/IP 探测弹窗替代。
  - **跨设备通知与高阶流转（`assistantA2a` / `notif.forward`）**：已完成 `continuity.setMitalkId` 本地桥接与 `assistantA2a` 服务注册；面向高阶跨端 AI 任务流转的动态 topic 协商仍在完善中。
  - **小米互传设备名称与图标**：手机分享页显示设备名 **「我的 Linux」**（由 Lyra `TrustedDeviceInfoFrame` 的 `market_name` / `model_name` 字段提供）；由于手机端暂无 Linux 专用图标，仍保留 `device_type = 14`（Apple 笔记本图标）以确保展示 Linux 名称而非被类型 4 覆盖为「小米笔记本」。

---

## 运行时数据与日志目录

排查问题时可查看以下本机路径：

- **证书、身份、端点缓存与投屏配置**：`~/.local/share/hyperconnect-continuity/`
  - `device.json`、`device.csr`、`device-cert.pem`、`lv2-cert.pem`、`session.json`、`last-endpoints.json`、`mitalk-id.txt`、`wireless-mirror-profile.txt`、`clipboard-enabled.txt`
- **应用运行日志**：`~/.config/HyperConnect/logs/`
  - `main.log`、`renderer.log`、`interconnect-devices.log`、`interconnect-transfer.log`、`mitalksdk.log`、`agent.log`
- **互联设备缓存与历史记录**：`~/.config/HyperConnect/interconnect/`
- **小米互传默认接收目录**为系统下载目录下的 `HyperConnect` 文件夹，通常是 `~/Downloads/HyperConnect`。可在「设置 → 设备互联 → 小米互传 → 接收文件夹」中更改。

---

## 架构概览

Electron 客户端通过 Unix 套接字与 Rust 守护进程 [`mi-continuity-linux`](./continuity-runtime-linux) 通信。守护进程通过 mDNS 发现设备，用 Lyra 处理文件互传和剪贴板同步，投屏与键鼠控制则交给 `adb` 和 `scrcpy`。

```text
+-------------------------------------------------------------------+
|  HyperConnect Electron 客户端 (Linux x86_64 / ARM64, Electron 40.2.1)|
|  - 设备工作台 UI / 无线画质切换 / 应用内无线 ADB 配对弹窗         |
+---------------------------------+---------------------------------+
                                  | Unix Socket JSON-RPC 2.0
                                  | ($XDG_RUNTIME_DIR/miclaw-interconnect-generic.sock)
                                  v
+-------------------------------------------------------------------+
|  continuity-runtime-linux (mi-continuity-linux, Rust)             |
|  +-- mDNS / 设备监管 (mdns.rs / advertisement.rs / main.rs)       |
|  +-- Lyra 认证与 KCP 加密链路 (handshake.rs / transport.rs)       |
|  +-- 双向文件互传 & 剪贴板 (file_*.rs / share_*.rs / clipboard*)  |
|  +-- scrcpy / ADB 调度与画质档案 (scrcpy.rs)                      |
+--------------------+---------------------------+------------------+
                     | Lyra UDP/KCP              | ADB (USB / TCP)
                     v                           v
              +----------------------------------------+
              |     Xiaomi HyperOS 手机端              |
              |  - com.milink.service (互传/剪贴板)    |
              |  - adbd + scrcpy-server (投屏/控制)    |
              +----------------------------------------+
```

---

## 源码范围与目录结构

仓库包含原创 Rust 守护进程、Linux 适配与打包脚本、测试和文档，授权范围见 [`LICENSE`](./LICENSE)。客户端运行时目录 `HyperConnect_AI/`、`HyperConnect_AI-arm64/` 和安装包产物均由 [`.gitignore`](./.gitignore) 排除。

```text
.
├── LICENSE                                   # All Rights Reserved + PolyForm Strict 1.0.0 许可协议
├── continuity-runtime-linux/                 # [PolyForm Strict 1.0.0] Rust 原生互联守护进程 (mi-continuity-linux v1.2.0)
│   ├── Cargo.toml
│   ├── assets/icons/                         # 内置透明背景 HyperOS 应用图标（gallery / notes / files / settings）
│   └── src/
│       ├── main.rs                           # JSON-RPC 2.0 服务端、状态持久化与设备监管循环
│       ├── account.rs                        # 小米账号令牌、CSR 与 miconnect / LV2 证书管理
│       ├── advertisement.rs                  # 小米 DNS-SD AppData 广播载荷编解码
│       ├── mdns.rs                           # 多播/单播 mDNS 探测与真实局域网网卡过滤
│       ├── networking.rs                     # 服务列表与 assistantFile / assistantA2a 宣告
│       ├── handshake.rs                      # Lyra ECDH/ECDSA 双向握手、KCP 心跳超时与会话管理
│       ├── transport.rs / wire.rs            # Lyra KCP 加密链路与二进制协议编解码
│       ├── file_*.rs / share_*.rs            # miLyraShareTransfer 双向文件互传队列与传输引擎
│       ├── message_center.rs                 # universalClipboard 与消息中心协议编解码
│       ├── clipboard.rs / clipboard_files.rs # Wayland/X11 剪贴板监听与文件读取
│       ├── wayland_clipboard.rs              # 原生 Wayland data-control 事件驱动剪贴板后端
│       ├── scrcpy.rs                         # adb/scrcpy 调度、无线配对、导航按键与画质档案控制
│       └── private.rs / http.rs / lib.rs     # 原子文件持久化与 HTTP 请求辅助
├── tools/patch-linux-tray.py                 # 幂等应用/升级完整 v2 Linux 系统托盘与窗口补丁
├── build-deb.sh                              # 打包生成 .deb（支持 --arch amd64|arm64）
├── build-rpm.sh                              # 打包生成 .rpm（支持 --arch x86_64|aarch64）
├── build-arch.sh                             # 调用 packaging/arch/PKGBUILD 生成 .pkg.tar.zst（支持 x86_64/aarch64）
├── build-appimage.sh                         # 打包生成跨发行版单文件 .AppImage（支持 x86_64/aarch64）
├── build-tarball.sh                          # 打包生成通用便携 .tar.gz 压缩包（支持 x64/arm64）
├── prepare-arm64.sh                          # 交叉编译 ARM64 守护进程并组装 HyperConnect_AI-arm64/
├── build-all.sh                              # 一键构建全部格式（支持 --arch amd64|arm64|all）
├── packaging/arch/PKGBUILD                   # Arch Linux / Manjaro PKGBUILD 构建描述（x86_64 / aarch64）
├── packaging/aur-bin/                        # AUR hyperconnect-ai-bin 的 PKGBUILD 与 .SRCINFO
├── docs/images/                              # README 封面与使用说明截图
├── launch.sh                                 # 本地目录直接启动脚本（自动识别 x86_64 / aarch64）
├── install-desktop.sh                        # 安装当前用户级 .desktop 启动器
├── .gitignore                                # 忽略运行时目录、各类安装包产物、target/ 与日志
└── HyperConnect_AI/                          # [需本地准备，已忽略] Electron 40.2.1 应用与资源目录（ARM64 为 HyperConnect_AI-arm64/）
    ├── hyperConnect
    └── resources/
        ├── app.asar                          # 已适配 Linux Continuity IPC 与 UI 弹窗的客户端包
        └── native-interconnect/linux/
            ├── manifest.json
            ├── mi-continuity-linux           # Rust 编译输出的原生守护进程
            └── scrcpy/                       # Linux 版 adb、scrcpy、scrcpy-server
```

---

## 从源码构建

仓库中的 [Rust 守护进程](./continuity-runtime-linux) 可单独编译和测试。要启动完整客户端或制作安装包，还需在本地准备 Electron 运行时。以下命令均在项目根目录执行。

### 1. 环境准备

- Rust 工具链（`edition = "2024"`）
- 系统库（以 Debian / Ubuntu / Deepin 为例）：`pkg-config`、`libx11-dev`、`libsecret-1-0`、`dpkg-deb` 等
- 若需本地运行桌面端，请准备好已适配 Linux x64 运行时的 `HyperConnect_AI/` 目录（含 Electron 40.2.1、`better-sqlite3` / `keytar` / `sharp` 原生扩展以及 `resources/native-interconnect/linux/scrcpy/`）

### 2. 运行测试与编译

```bash
python3 -m unittest discover -s tests -v   # 需要 Node.js，deb 集成测试还需要 cc、binutils 和 dpkg-deb
cargo test --manifest-path continuity-runtime-linux/Cargo.toml
cargo build --release --manifest-path continuity-runtime-linux/Cargo.toml
```

### 3. 为 glibc 2.31 构建兼容组件

在项目根目录运行以下命令。脚本可通过 Docker 或 Podman 提供编译环境。已安装 Rust 对应目标、Node.js、npm、Clang、目标架构的 GCC、make、Python 3、binutils 和 dpkg-deb 时，可加 `--runtime local` 直接编译。

```bash
./tools/build-compat-natives.sh --arch arm64    # 也支持 amd64 或 all
./prepare-arm64.sh                             # 已有 HyperConnect_AI-arm64/ 可跳过
./build-deb.sh --arch arm64
```

构建器按校验清单解包 Debian 11 的 glibc 2.31 和 C++ 运行库，使用 Electron 40.2.1 头文件构建 SQLite 扩展。可用 `COMPAT_DEBIAN_MIRROR` 指定 Debian 镜像根地址。所有本地打包格式都会从 `.build-cache/compat/{arm64,x64}/` 读取成对的产物，在暂存目录更新 ASAR 元数据并检查最终 ELF。修改 Rust 源码后请重新构建兼容组件。可用 `COMPAT_OUT_ROOT` 指定另一缓存目录。

ARM64 打包默认检查主程序、守护进程和 SQLite 模块，要求 GLIBC 不超过 2.31、GLIBCXX 不超过 3.4.28。x64 使用兼容缓存时也会强制校验，无缓存时默认告警。可用 `ENFORCE_GLIBC_MAX=1` 在两种架构上强制校验，或在明确只面向较新系统时调整 `MAX_GLIBC` 和 `MAX_GLIBCXX`。直接执行 `./launch.sh` 使用原应用目录，打包不会改写该目录。

### 4. 更新守护进程并运行或重新打包

本地打包脚本会在暂存副本中修补 `resources/app.asar`，需要 Python 3。运行时结构不匹配时构建会停止。直接运行前可手动修补准备好的运行时（会修改该文件）：

```bash
python3 tools/patch-linux-tray.py HyperConnect_AI/resources/app.asar
```

```bash
cp continuity-runtime-linux/target/release/mi-continuity-linux \
   HyperConnect_AI/resources/native-interconnect/linux/mi-continuity-linux

# 方式 A：在当前目录直接运行
./launch.sh
# 可选：写入当前用户应用菜单
./install-desktop.sh

# 方式 B：打包为发行版安装包（支持 .deb / .rpm / .pkg.tar.zst / .AppImage / .tar.gz）
./build-all.sh --arch amd64    # 仅打包 x86_64
./tools/build-compat-natives.sh --arch arm64  # 准备兼容组件
./prepare-arm64.sh             # 组装 HyperConnect_AI-arm64/
./build-all.sh --arch all      # 同时打包 x86_64 与 ARM64 全部格式
```

---

## 技术实现细节

- **断连检测、状态细分与设备去重**：
  - Lyra 会话在无流量时每 **4 秒**发送 KCP `ping()` 心跳，超过 **10 秒**无对端活跃响应或连续 **6 秒**未确认即判定离线；mDNS 未复现端点 TTL 收紧至 **20 秒**（ADB 记录 **30 秒**）并在单播探测包携带 `QU`（`0x8001`）标记；
  - 守护进程实时追踪 `adbReady` 状态并输出至设备列表，区分「**局域网连接（投屏未配对）** / **仅互传/剪贴板（投屏未配对）**」与「**局域网连接 · 投屏已就绪**」，按设备 `id` 排序去重，避免虚假「已连接」状态。
- **投屏流畅度与快捷控制**：
  - 不额外堆叠 `--video-buffer`，消除无线/有线下的缓冲拖影与打字粘滞感；
  - 启用 `persist.security.adbinput=1` 时自动附带 `--no-mouse-hover`，防止鼠标移动触发大量 `ACTION_HOVER_MOVE` 导致 Android 输入法 ANR；
  - 支持 `interconnect.sendNavigationCommand`（返回 / 桌面 / 最近任务 `adb shell input keyevent`），并在 Linux 设置页展示与 `scrcpy` 实际按键一致的快捷键说明（`Alt+S` / `Alt+H` / `Alt+B`）。
- **Electron 40.2.1 / Chromium 144 与 Linux UI/崩溃修复**：
  - 修复 `quickLock.js` 中可能导致 Chromium GPU 进程异常退出的 `--use-gl=egl` 参数；
  - 使用 Linux 无边框 DOM 标题栏与窗口缩放控件替代 Chromium `titleBarOverlay` 覆盖层，消除设置弹窗与右侧助手栏 `[+]` 按钮右上角白块遮挡，并加宽小米互传设备球标题栏避免长设备名截断；
  - 将小米互传通知弹窗切换为高对比卡片样式，动作按钮文案适配 Linux（`打开` / `存储位置查看`）；
  - 将运行时内置 `sharp` 从 `0.33.5`（`libvips@1.0.4`）升级至 **`0.34.5`**（`@img/sharp-libvips-*@1.2.4`），彻底解决 Linux 互传发送图片/视频生成缩略图时触发 `VImage8.h` 断言 `SIGABRT` 闪退的问题；
  - Linux 打包时通过 `tools/patch-linux-tray.py` 幂等修补 `main.js` 与 `quickLock.js`（兼容未修补、v1、v2 仅托盘版与已完整修补的 `app.asar`）：使用 `tray.setContextMenu()` 绑定原生 `DBusMenu` 并在设备状态/语言/主题变化时防抖同步，左键切换主窗口（含失焦防抖保护），优化 Wayland 窗口唤醒与隐藏窗口下文件选择框父窗口行为，移除 Windows 专属 `\u2007` 填充字符与首尾多余分隔线，禁用设备名分组标题点击，并导出 `CHROME_DESKTOP` / `app.setDesktopName("hyperconnect-ai.desktop")` 关联桌面入口；同时为非 `passportapi` 业务 SID（如 `micloud`）二次验证接入共享 `ValidationWindow` 与退避去重日志，并在 `continuity-ipc` 发送 RPC 前等待 `continuity-runtime` 握手完成（仅 `continuity.setMitalkId` 遇到该客户端断连时重试一次）；
  - 启动 `scrcpy` 前自动检测 `/dev/dri` 与动态链接 `libSDL2` 可用视频后端：无 DRM 节点时自动追加 `--render-driver=software`，发现显式指定 `dummy` 视频驱动时提示无法显示窗口；捕获并诊断 `scrcpy` stdout/stderr，将启动失败或非零退出原因回传至界面与日志；
  - 使用系统 `libsecret`（`keytar`）与系统 `python3` / `git` / `ripgrep`。

---

## 许可协议与免责声明

- 本仓库中的原创 Rust 守护进程 [`continuity-runtime-linux`](./continuity-runtime-linux) 及打包/启动脚本采用 **All Rights Reserved + PolyForm Strict License 1.0.0** 授权（详见根目录 [`LICENSE`](./LICENSE) 及 [`Cargo.toml`](./continuity-runtime-linux/Cargo.toml)）：仅允许个人或非商业用途的本地运行、学习与评估；**未经作者书面授权，禁止任何修改、二开（衍生作品）、二次分发或商业使用**。
- **授权与联系方式**：如需申请二开、分发或商业授权，请发送邮件至 `dongnoah@hotmail.com` 联系作者（`Noah0932`）；常规问题反馈可通过 GitHub Issues 提交。
- 「小米」、「HyperOS」、「小米互联服务 / HyperConnect」等相关名称、图标与官方客户端二进制的知识产权均归小米公司所有。本项目为独立的社区兼容层与技术研究实现，与小米公司无官方关联。

---

## 社区支持

[Linux.do](https://linux.do) 中文科技社区
