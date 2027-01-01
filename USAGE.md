# 使用方法说明（HyperConnect Continuity for Linux）

本文档面向最终用户，介绍如何在 Linux 桌面端安装、配对、使用「小米互传」「跨设备剪贴板」「妙享桌面与最近应用窗口」，以及常见网络与输入法问题的排查方式。

---

## 目录

- [一、安装与启动](#一安装与启动)
- [二、手机端前置配置（HyperOS / 小米手机）](#二手机端前置配置hyperos--小米手机)
- [三、连接设备与无线 ADB 配对](#三连接设备与无线-adb-配对)
- [四、使用妙享桌面与最近应用](#四使用妙享桌面与最近应用)
  - [1. 整屏镜像与单应用独立窗口](#1-整屏镜像与单应用独立窗口)
  - [2. 切换「无线高清 / 无线流畅」](#2-切换无线高清--无线流畅)
  - [3. 有线 USB 直连模式](#3-有线-usb-直连模式)
  - [4. 投屏中文输入法与鼠标控制](#4-投屏中文输入法与鼠标控制)
- [五、使用小米互传（双向文件收发）](#五使用小米互传双向文件收发)
- [六、使用跨设备剪贴板](#六使用跨设备剪贴板)
- [七、云服务、超级小爱与米家联动](#七云服务超级小爱与米家联动)
- [八、常见问题排查（FAQ）](#八常见问题排查faq)

---

## 一、安装与启动

### 方式 1（推荐）：通过包管理器软件源安装

- **Debian / Ubuntu / Deepin / Mint（APT 源）**：
  ```bash
  curl -fsSL https://noah0932.github.io/hyperconnect-linux/hyperconnect-ai.gpg \
    | sudo tee /usr/share/keyrings/hyperconnect-ai.gpg >/dev/null
  echo "deb [signed-by=/usr/share/keyrings/hyperconnect-ai.gpg] https://github.com/Noah0932/hyperconnect-linux/releases/latest/download/ ./" \
    | sudo tee /etc/apt/sources.list.d/hyperconnect-ai.list
  sudo apt update && sudo apt install hyperconnect-ai
  ```
- **Fedora / RHEL / openSUSE（DNF 源）**：
  ```bash
  sudo curl -fsSL https://noah0932.github.io/hyperconnect-linux/rpm/hyperconnect-ai.repo \
    -o /etc/yum.repos.d/hyperconnect-ai.repo
  sudo dnf install hyperconnect-ai
  ```
- **Arch Linux / Manjaro / Arch ARM（Pacman 源）**：
  在 `/etc/pacman.conf` 添加（`aarch64` 请把 `x86_64` 替换为 `aarch64`）：
  ```ini
  [hyperconnect-ai-x86_64]
  SigLevel = Optional TrustAll
  Server = https://github.com/Noah0932/hyperconnect-linux/releases/latest/download
  ```
  国内环境亦可使用 CNB Releases 作为 `Server = https://cnb.cool/noah0932/hyperconnect-linux/-/releases/download/v2.0.5.610-2`，随后执行 `sudo pacman -Sy hyperconnect-ai`。
- **Homebrew（Linuxbrew）**：
  ```bash
  brew tap Noah0932/tap
  brew install hyperconnect-ai
  ```

### 方式 2：手动下载发行版格式包（根据自己的发行版与架构决定：`amd64/x86_64` 或 `arm64/aarch64`）

- **Debian / Ubuntu / Deepin / Mint (`.deb`)**：
  ```bash
  sudo apt install ./hyperconnect-ai_2.0.5.610-2_amd64.deb      # x86_64
  # sudo apt install ./hyperconnect-ai_2.0.5.610-2_arm64.deb    # ARM64
  ```
- **Fedora / RHEL / openSUSE (`.rpm`)**：
  ```bash
  sudo dnf install ./hyperconnect-ai-2.0.5.610-2.x86_64.rpm   # x86_64（openSUSE 用 zypper install）
  # sudo dnf install ./hyperconnect-ai-2.0.5.610-2.aarch64.rpm # ARM64
  ```
- **Arch Linux / Manjaro / Arch ARM (`.pkg.tar.zst`)**：
  ```bash
  sudo pacman -U ./hyperconnect-ai-2.0.5.610-2-x86_64.pkg.tar.zst   # x86_64
  # sudo pacman -U ./hyperconnect-ai-2.0.5.610-2-aarch64.pkg.tar.zst # ARM64
  ```
- **任意发行版单文件绿色版 (`.AppImage`)**：
  ```bash
  chmod +x HyperConnect_AI-2.0.5.610-2-x86_64.AppImage          # ARM64 为 *-aarch64.AppImage
  ./HyperConnect_AI-2.0.5.610-2-x86_64.AppImage
  ```
- **通用便携压缩包 (`.tar.gz`)**：
  ```bash
  tar -xzf hyperconnect-ai-2.0.5.610-2-linux-x64.tar.gz         # ARM64 为 *-linux-arm64.tar.gz
  cd hyperconnect-ai-2.0.5.610-2-linux-x64
  ./launch.sh
  ```

> **ARM64 设备与旧版 GLIBC（如麒麟 V10 SP1）说明**：
> - ARM64 版安装包不包含 `x86_64` 的内置 `scrcpy`/`adb` 二进制，如需使用「妙享桌面 / 最近应用」，请额外安装系统源提供的 `scrcpy` 与 `adb`（例如 `sudo apt install scrcpy adb`、`sudo dnf install scrcpy android-tools` 或 `sudo pacman -S scrcpy android-tools`），并确保 SDL2 包含当前会话所需的后端。部分麒麟 V10 SP1 系统的 SDL2 仅含 `wayland` 和 `dummy`，在 X11 下需安装带 `x11` 后端的版本。
> - 在缺少 `/dev/dri`（`card*`/`renderD*`）且有 `DISPLAY` 的平台上，启动器会自动回退至 `--ozone-platform=x11`（保留用户显式设置），守护进程会自动为 `scrcpy` 追加 `--render-driver=software`。
> - 旧版 ARM64 包中的 SQLite 模块和守护进程可能要求 GLIBC 2.34。glibc 2.31 用户请使用兼容包。构建者可按 [README 的兼容构建步骤](README.md#3-为-glibc-231-构建兼容组件) 重建并打包。

系统包安装完成后可通过以下任意方式启动：
- 在系统应用菜单打开 **「小米互联服务 (HyperConnect AI)」**；
- 在终端运行：
  ```bash
  hyperconnect-ai
  ```

### 方式 3：直接从本地目录启动

如果使用的是本地解压目录（包含 `HyperConnect_AI/`）：

```bash
./launch.sh
```

如需添加当前用户级桌面应用图标：

```bash
./install-desktop.sh
```

### 首次登录

1. 打开应用后，在引导页或左上角登录与手机**相同的小米账号**。
2. 确保电脑和手机处于**同一局域网**（例如连接同一个 Wi-Fi 路由器或同一内网网段）。
3. 首次启动会自动在 `~/.local/share/hyperconnect-continuity/` 生成本地设备密钥和 `miconnect` 设备证书，无需手动导入。

---

## 二、手机端前置配置（HyperOS / 小米手机）

### 1. 基础互联开关（互传与剪贴板）

1. 在手机进入 **设置 → 更多连接 / 设备互联**，确保 **互联互通 / 小米互传 / 跨设备剪贴板** 相关开关已启用。
2. 确保手机与电脑登录**同一小米账号**且处于同一局域网。

### 2. 调试开关（用于妙享桌面与应用窗口）

Linux 端通过开源 `adb` + `scrcpy` 驱动手机投屏与键鼠控制，需在手机开启以下调试开关：

1. 进入 **设置 → 我的设备 → 全部参数与信息**，连续点击 **OS 版本** 约 7 次，直至提示「您已处于开发者模式」。
2. 进入 **设置 → 更多设置 → 开发者选项**，依次开启：
   - **USB 调试**：用于 USB 有线直连与基础调试授权；
   - **无线调试**：用于局域网免插线投屏；
   - **USB 调试（安全设置）**（**强烈建议开启**）：对应系统属性 `persist.security.adbinput`，开启后 PC 鼠标可通过精确触控注入并启用 `--no-mouse-hover`，有效避免输入法卡顿。

> 如果未开启「USB 调试（安全设置）」，程序仍可投屏并自动回退为 `-M`（UHID 物理鼠标），但鼠标悬停和部分系统弹窗操作兼容性会略弱于开启状态。

---

## 三、连接设备与无线 ADB 配对

### 自动发现与连接状态说明

手机开启「无线调试」并连入同一 Wi-Fi 后，守护进程会自动发送 mDNS 探测并发现手机：
- 出现 **「局域网连接（投屏未配对）」**（或 **「我的设备」** 中的 **「仅互传/剪贴板（投屏未配对）」**）时，表示电脑与手机之间的 Lyra 局域网通道已在线，可直接进行 **小米互传** 和 **跨设备剪贴板** 同步，但 **ADB 投屏通道尚未完成配对/授权**。
- 完成本机 USB 或无线 ADB 配对授权后，状态会刷新为 **「局域网连接 · 投屏已就绪」**（设备列表显示 **「已连接」**），此时即可点击 **「妙享桌面」**、**「最近应用」** 或相册/笔记/文件管理图标打开投屏窗口。
- 若尚未发现任何手机，界面会显示「妙享桌面 · 添加设备」引导页。

![设备互联发现引导页](./docs/images/device-connect-guide.jpg)

### 首次无线 ADB 配对或局域网搜索不到设备

如果在局域网中未自动发现设备，或点击投屏时弹出连接提示窗：

1. 在主界面点击 **「扫码添加」**（或直接点击妙享桌面触发配对弹窗）。
2. 在手机打开 **设置 → 更多设置 → 开发者选项 → 无线调试 → 使用配对码配对设备**，此时手机会显示：
   - **IP 地址和端口**（例如 `192.168.1.8:37123`）
   - **6 位无线配对码**（例如 `482910`）
3. 在电脑弹窗中：
   - 第一栏可点击下方自动扫描到的候选地址快捷填入，或手动输入手机的 `IP:端口`（若只需刷新局域网互传发现，也可以仅填入手机 IP 并点击扫描探测）；
   - 第二栏填入手机显示的 **6 位配对码**；
   - 点击确认提交，系统会自动执行 `adb pair` 并尝试 `adb connect`，配对成功后即可直接进入投屏。

> **为什么不用手机相机扫码？**
> 手机相机直接扫码依赖 Windows 客户端专属云端通道，Linux 端点击「扫码添加」会打开应用内无线调试配对与单播 IP 探测面板作为替代入口。

![添加与探测小米设备弹窗](./docs/images/add-device-modal.png)

![无线投屏配对弹窗](./docs/images/wireless-pair-modal.png)

---

## 四、使用妙享桌面与最近应用

### 1. 整屏镜像与单应用独立窗口

在手机设备工作台卡片中：
- 点击 **「妙享桌面」**：打开完整手机屏幕投屏窗口；
- 点击 **「相册」「笔记」「文件管理」「设置」** 等应用图标：通过 `scrcpy --new-display` 在手机后台创建独立虚拟显示窗口并直接打开对应应用（保留顶部手机状态栏，自动适配高清晰度 DPI）。
- 投屏窗口默认快捷键：`Alt+B`（返回上一级）、`Alt+H`（回到桌面）、`Alt+S`（最近任务）；也可在 **设置 → 设备互联 → 妙享桌面** 中查看对应说明。

![手机设备工作台与妙享桌面入口](./docs/images/device-workbench.png)

打开整屏镜像或点击独立应用图标后，Linux 桌面可同时平铺运行整屏「妙享桌面」与「笔记」「相册」等独立虚拟屏窗口：

![Linux 桌面多窗口投屏实景](./docs/images/mirrored-windows.jpg)

### 2. 切换「无线高清 / 无线流畅」

在 Wi-Fi 环境较好与较差时，可随时在以下任意位置一键切换无线模式（设置会自动持久化保存，**重开投屏窗口后生效**）：
- **快捷入口**：手机工作台 **「妙享桌面」卡片右上角** 的 `无线高清 / 无线流畅` 胶囊开关；
- **设置入口**：**设置 → 设备互联 → 妙享桌面 → 无线投屏模式**。

各模式参数对比：
- **无线高清**（默认）：`H.265`（Android 10+）、`2400px`、`6Mbps`、`60fps`、`60ms` 音频缓冲。适合 5 GHz Wi-Fi 信号良好时使用，文字与图片最清晰。
- **无线流畅**：`H.265`（Android 10+）、`1600px`、`3Mbps`、`60fps`、`80ms` 音频缓冲。适合路由器隔墙、丢包/重传偏高时降低卡顿和音画抖动，同时保持 `--new-display` 排版比例不变。

![设备互联设置与无线投屏模式](./docs/images/settings-interconnect.png)

### 3. 有线 USB 直连模式

用 USB 数据线连接手机与电脑并在手机弹窗中点击 **「允许 USB 调试」** 后：
- 系统会自动优先选择有线 USB 通道（即使同一设备也连着无线调试）；
- 有线模式下不受「无线流畅」降档限制，自动启用满画质与低延迟参数：`--max-size=0`（原生分辨率）、`12Mbps`、`60fps`、`30ms` 音频缓冲。

### 4. 投屏中文输入法与鼠标控制

1. **切换中英文输入**：投屏默认使用 `-K`（UHID 外接物理键盘）与 `--display-ime-policy=local`。在投屏窗口打字时，请使用**手机端当前输入法**配置的实体键盘切换快捷键（通常为 **`Shift`** 或 **`Ctrl + Space`**，视搜狗 / 百度 / 小米自带 / Gboard 设置而定）。
2. **找不到候选词栏**：部分手机输入法默认隐藏外接键盘候选栏，请在手机对应输入法设置中开启「硬件键盘 / 外接键盘候选词显示」。

---

## 五、使用小米互传（双向文件收发）

- **手机发送到电脑**：
  1. 在手机相册、文件管理或任意应用点击 **发送 / 分享**，在小米互传列表中选择电脑端设备（分享页显示为 **「我的 Linux」**）；
  2. 电脑端弹出接收提示（或在信任后自动接收）。接收完成后，可在通知中点击「在文件夹中显示」，单个文件还可直接「打开」。默认保存位置为 `~/Downloads/HyperConnect`；
  3. 如需更改保存路径，可前往 **设置 → 设备互联 → 小米互传 → 接收文件夹 → 更改路径**。
- **电脑发送到手机**：
  1. 在应用内切换到目标手机设备工作台，将文件/文件夹直接**拖拽到工作台区域**，或点击传输按钮选择文件；
  2. 在手机端弹出的互传确认提示点击接收即可。

传输中点击「隐藏」只收起通知，传输仍会继续。点击「取消发送」或「取消接收」会中止传输。

通知跟随应用的浅色或深色主题。在已开启模糊效果的 KWin X11 桌面上，应用会通过 `xprop` 请求窗口背景模糊。原生 Wayland、未安装 `xprop` 或桌面未开启模糊时，卡片仍使用高对比度的半透明底色。

![小米互传的浅色和深色通知预览](./docs/images/midrop-notifications.png)

<table>
  <tr>
    <td align="center" width="38%">
      <img src="./docs/images/phone-share-sheet.jpg" alt="手机端小米互传分享菜单" width="240" />
      <br />
      <sub><b>手机端发送：</b>分享菜单中选中对应电脑接收端</sub>
    </td>
    <td align="center" width="62%">
      <img src="./docs/images/file-transfer.png" alt="小米互传设备发现页面" width="100%" />
      <br /><br />
      <img src="./docs/images/file-received-toast.png" alt="小米互传接收完成提示" width="320" />
      <br />
      <sub><b>电脑端接收：</b>小米互传设备雷达页与接收完成悬浮通知</sub>
    </td>
  </tr>
</table>

---

## 六、使用跨设备剪贴板

1. 确认 **设置 → 设备互联 → 内容同步 → 跨设备剪贴板** 已开启。
2. 手机端复制文字或图片后，可在电脑直接 `Ctrl + V` 粘贴；
3. 电脑端复制文字、图片或从文件管理器复制文件后，可在手机端输入框或支持粘贴的应用中粘贴。

> **Wayland 兼容性说明**：在支持 `ext-data-control-v1` 或 `wlr-data-control-unstable-v1` 协议的 Wayland 合成器（如 niri、Sway、Hyprland 等 wlroots 系桌面、KDE Plasma、COSMIC 等）上，守护进程会自动启用原生 Wayland 剪贴板后端，无需依赖 XWayland 剪贴板桥；在 X11 会话或未提供/拒绝 `data-control` 协议的合成器（如旧版 GNOME）上，会自动回退到 X11 / XWayland 后端。

---

## 七、云服务、超级小爱与米家联动

除了设备互传与无线投屏外，客户端左侧栏还集成了解析同一小米账号下的云服务与 AI 助手功能：

1. **云服务（相册 / 笔记 / 查找设备）**：
   - **相册**：按照片、相册、视频、最近删除浏览与管理小米云相册，并查看传输列表；
   - **笔记**：在线浏览、检索与编辑小米云笔记，右侧内置「笔记助手」可辅助总结与整理；
   - **查找设备**：查看账号绑定手机、耳机等设备最近的定位信息与在线时间。
2. **超级小爱与互联助手（`@` 设备联动）**：
   - 在 **超级小爱 → 新建对话** 或右侧 **互联助手** 输入 `@` 即可唤出在线设备列表（如 `@Noah的REDMI K90 Ultra`），调用对应技能执行跨端对话或工具调度；
   - 若账号下存在米家家庭设备，可在 **设置 → 超级小爱 → 米家** 中勾选授权 AI 助手访问的家庭范围。

<table>
  <tr>
    <td align="center" width="50%">
      <img src="./docs/images/cloud-album.png" alt="云服务相册界面" width="100%" />
      <br />
      <sub><b>云服务 · 相册</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="./docs/images/cloud-notes.jpg" alt="云服务笔记与笔记助手" width="100%" />
      <br />
      <sub><b>云服务 · 笔记</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="./docs/images/cloud-find-device.jpg" alt="云服务查找设备" width="100%" />
      <br />
      <sub><b>云服务 · 查找设备</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="./docs/images/settings-mijia.png" alt="设置米家家庭权限" width="100%" />
      <br />
      <sub><b>设置 · 米家家庭列表</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="65%">
      <img src="./docs/images/super-xiaoai.jpg" alt="超级小爱新建对话界面" width="100%" />
      <br />
      <sub><b>超级小爱 · 对话窗口</b></sub>
    </td>
    <td align="center" width="35%">
      <img src="./docs/images/assistant-at-device.png" alt="互联助手 @ 设备选择列表" width="240" />
      <br />
      <sub><b>互联助手：</b>输入 <code>@</code> 选择在线设备</sub>
    </td>
  </tr>
</table>

---

## 八、常见问题排查（FAQ）

### 1. 无线投屏一卡一卡的，或打字反应慢？
- 点击「妙享桌面」卡片右上角切换为 **「无线流畅」**，然后关闭当前投屏窗口重新打开；
- 确认手机开启了开发者选项中的 **「USB 调试（安全设置）」**；
- 尽量让手机与电脑连接到同一个 5 GHz Wi-Fi（避免远距离穿墙导致的 20% 级空口丢包），或直接插 USB 线使用有线模式。

### 2. 之前连上过，手机重启或换 Wi-Fi 后投屏失败？
- Android 手机在重启或切换 Wi-Fi 后，**无线调试开关通常会自动关闭**且端口会随机变更；
- 请重新打开手机 **开发者选项 → 无线调试**，若仍无法自动回连，点击电脑端 **「扫码添加」** 用新端口重新配对或扫描一次即可。

### 3. 设备显示「离线」或列表里搜不到手机？
- 检查两端是否处于同一网段（例如电脑连着校园网有线而手机在另一个子网 Wi-Fi，或电脑开启了全局 VPN / 代理 TUN 虚拟网卡）；
- 如果路由器开启了 **AP 隔离 / 禁用了 mDNS 多播**，请点击 **「扫码添加」**，在第一栏手动输入手机当前局域网 IP 进行定向探测。

### 4. Linux Mint Cinnamon 托盘右键空白黑条，或 KDE Plasma Wayland 等桌面托盘点击无响应？
- Linux 版系统托盘基于 D-Bus `StatusNotifierItem` / `DBusMenu` 协议实现，与 `--ozone-platform=x11` 无关；请升级至已包含托盘修复的安装包并完全重启应用。
- 本地打包会自动运行 `tools/patch-linux-tray.py`（幂等兼容未修补、v1 与已修补的 `app.asar`）。若直接从源码目录启动尚未修补的客户端，请先执行 `python3 tools/patch-linux-tray.py HyperConnect_AI/resources/app.asar`。
- 修复后已绑定原生 `DBusMenu`（并移除 Windows 专属 `\u2007` 空白填充与首尾多余分隔线、禁用设备名分组标题的点击行为），支持**左键点击**托盘图标切换主窗口显示/隐藏，**右键点击**打开原生系统托盘菜单（显示主窗口 / 新建对话 / 在线手机「妙享桌面」 / 发送文件 / 设置 / 退出）。

### 5. 麒麟 V10 SP1 / glibc 2.31 启动报错、无 `/dev/dri` 登录闪退或投屏无窗口？
- **启动报 `GLIBC_2.33/2.34 not found`**。记录启动器提示的组件名称和 `ldd --version` 的首行，换用兼容包。设置 `HYPERCONNECT_SKIP_PREFLIGHT=1` 只能跳过检查，无法补齐缺失的符号。
- **无 `/dev/dri`（hvgr/hisi）点击登录闪退**：启动器在未发现 `/dev/dri/card*` 与 `/dev/dri/renderD*` 且有 `DISPLAY` 时会自动启用 `ELECTRON_OZONE_PLATFORM_HINT=x11` 与 `--ozone-platform=x11`；如需手动指定，可自行传 `--ozone-platform=...` 或环境变量；
- **ARM64 投屏无窗口**。先运行 `command -v scrcpy adb` 检查两个命令，再用 `ldd "$(command -v scrcpy)" | grep SDL` 确认实际加载的库。X11 会话需带 X11 视频后端的 SDL2。若安装了自编译的版本，可在启动前设置 `LD_LIBRARY_PATH` 和 `SDL_VIDEODRIVER=x11`。软件渲染不能补齐缺失的视频后端。设置 `SCRCPY_RENDER_DRIVER=auto` 可关闭自动软件渲染。

### 6. 如何查看运行日志或清理缓存？
- **应用日志**：`~/.config/HyperConnect/logs/`（含 `main.log`、`renderer.log`、`interconnect-devices.log`、`interconnect-transfer.log`）
- **守护进程证书与配置**：`~/.local/share/hyperconnect-continuity/`（含 `device.json`、`last-endpoints.json`、`mitalk-id.txt`、`wireless-mirror-profile.txt`、`clipboard-enabled.txt`）
- **默认接收文件目录**：`~/Downloads/HyperConnect`
