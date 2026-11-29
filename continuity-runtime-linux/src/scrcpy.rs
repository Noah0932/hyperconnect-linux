//! scrcpy + ADB + Wireless Debugging mDNS bridge for Linux "妙享桌面" and app windows.
use crate::mdns::AdbServiceEndpoints;
use std::{
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

static PAIRING_ACTIVE: AtomicBool = AtomicBool::new(false);
static ADD_DEVICE_ACTIVE: AtomicBool = AtomicBool::new(false);

pub struct ScrcpyTools {
    pub scrcpy: PathBuf,
    pub scrcpy_server: PathBuf,
    pub adb: PathBuf,
}

pub struct AppShortcut {
    pub id: &'static str,
    pub name: &'static str,
    pub package: &'static str,
}

pub const DEFAULT_APPS: &[AppShortcut] = &[
    AppShortcut {
        id: "app-gallery",
        name: "相册",
        package: "com.miui.gallery",
    },
    AppShortcut {
        id: "app-notes",
        name: "笔记",
        package: "com.miui.notes",
    },
    AppShortcut {
        id: "app-files",
        name: "文件管理",
        package: "com.android.fileexplorer",
    },
    AppShortcut {
        id: "app-settings",
        name: "设置",
        package: "com.android.settings",
    },
    AppShortcut {
        id: "app-camera",
        name: "相机",
        package: "com.android.camera",
    },
    AppShortcut {
        id: "app-wechat",
        name: "微信",
        package: "com.tencent.mm",
    },
    AppShortcut {
        id: "app-alipay",
        name: "支付宝",
        package: "com.eg.android.AlipayGphone",
    },
    AppShortcut {
        id: "app-douyin",
        name: "抖音",
        package: "com.ss.android.ugc.aweme",
    },
    AppShortcut {
        id: "app-bili",
        name: "哔哩哔哩",
        package: "tv.danmaku.bili",
    },
];

pub fn resolve_tools() -> Option<ScrcpyTools> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("scrcpy"));
        }
    }
    dirs.push(PathBuf::from(
        "/opt/hyperconnect-ai/resources/native-interconnect/linux/scrcpy",
    ));
    for dir in dirs {
        let scrcpy = dir.join("scrcpy");
        let server = dir.join("scrcpy-server");
        let adb = dir.join("adb");
        if scrcpy.is_file() && server.is_file() {
            let adb_path = if adb.is_file() {
                adb
            } else if Path::new("/usr/bin/adb").is_file() {
                PathBuf::from("/usr/bin/adb")
            } else {
                PathBuf::from("adb")
            };
            return Some(ScrcpyTools {
                scrcpy,
                scrcpy_server: server,
                adb: adb_path,
            });
        }
    }
    None
}

pub fn warm_adb_server() {
    if let Some(tools) = resolve_tools() {
        std::thread::spawn(move || {
            let _ = Command::new(&tools.adb)
                .arg("start-server")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        });
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AdbDeviceStatus {
    Ready(String),
    Unauthorized,
    NoneFound,
}

pub fn parse_adb_devices(output: &str) -> AdbDeviceStatus {
    let mut saw_unauthorized = false;
    for line in output.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        if state == "device" {
            return AdbDeviceStatus::Ready(serial.to_owned());
        }
        if state == "unauthorized" {
            saw_unauthorized = true;
        }
    }
    if saw_unauthorized {
        AdbDeviceStatus::Unauthorized
    } else {
        AdbDeviceStatus::NoneFound
    }
}

pub fn parse_adb_mdns_services(output: &str) -> AdbServiceEndpoints {
    let mut out = AdbServiceEndpoints::default();
    for line in output.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let svc = cols[1];
        let Ok(addr) = cols[cols.len() - 1].parse::<SocketAddr>() else {
            continue;
        };
        if svc.contains("_adb-tls-connect._tcp") && !out.connect.contains(&addr) {
            out.connect.push(addr);
        } else if svc.contains("_adb-tls-pairing._tcp") && !out.pairing.contains(&addr) {
            out.pairing.push(addr);
        }
    }
    out
}

fn prioritize_peer(addrs: Vec<SocketAddr>, peer_ip: Option<IpAddr>) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    if let Some(pip) = peer_ip {
        for a in &addrs {
            if a.ip() == pip && !out.contains(a) {
                out.push(*a);
            }
        }
    }
    for a in addrs {
        if !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

pub fn parse_adb_peer_ips(devices_output: &str, mdns_output: &str) -> Vec<IpAddr> {
    let mut ips = Vec::new();
    for line in devices_output.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let Some(serial) = cols.next() else {
            continue;
        };
        let state = cols.next().unwrap_or("");
        if state == "device" || state == "unauthorized" {
            if let Ok(sock) = serial.parse::<SocketAddr>() {
                let ip = sock.ip();
                if !ip.is_loopback() && !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
    }
    let eps = parse_adb_mdns_services(mdns_output);
    for addr in eps.connect.into_iter().chain(eps.pairing) {
        let ip = addr.ip();
        if !ip.is_loopback() && !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    ips
}

pub fn known_adb_peer_ips() -> Vec<IpAddr> {
    let adb = match resolve_tools() {
        Some(t) => t.adb,
        None => {
            if Path::new("/usr/bin/adb").is_file() {
                PathBuf::from("/usr/bin/adb")
            } else {
                PathBuf::from("adb")
            }
        }
    };
    let devs = Command::new(&adb)
        .arg("devices")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mdns = Command::new(&adb)
        .args(["mdns", "services"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    parse_adb_peer_ips(&devs, &mdns)
}

fn query_adb_devices_only(adb: &Path) -> AdbDeviceStatus {
    let out = Command::new(adb)
        .arg("devices")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    parse_adb_devices(&out)
}

fn collect_mdns_endpoints(
    adb: &Path,
    extra: &AdbServiceEndpoints,
    peer_ip: Option<IpAddr>,
) -> AdbServiceEndpoints {
    let adb_mdns = Command::new(adb)
        .args(["mdns", "services"])
        .output()
        .ok()
        .map(|o| parse_adb_mdns_services(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();

    let mut connect = extra.connect.clone();
    for a in adb_mdns.connect {
        if !connect.contains(&a) {
            connect.push(a);
        }
    }
    let mut pairing = extra.pairing.clone();
    for a in adb_mdns.pairing {
        if !pairing.contains(&a) {
            pairing.push(a);
        }
    }

    AdbServiceEndpoints {
        connect: prioritize_peer(connect, peer_ip),
        pairing: prioritize_peer(pairing, peer_ip),
    }
}

fn try_adb_connect(adb: &Path, addr: SocketAddr) -> AdbDeviceStatus {
    let target = addr.to_string();
    let _ = Command::new(adb)
        .args(["connect", &target])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    query_adb_devices_only(adb)
}

pub fn detect_or_connect_adb(
    adb: &Path,
    peer_ip: Option<IpAddr>,
    mdns_eps: &AdbServiceEndpoints,
) -> (AdbDeviceStatus, Vec<SocketAddr>) {
    match query_adb_devices_only(adb) {
        AdbDeviceStatus::Ready(s) => return (AdbDeviceStatus::Ready(s), Vec::new()),
        AdbDeviceStatus::Unauthorized => return (AdbDeviceStatus::Unauthorized, Vec::new()),
        AdbDeviceStatus::NoneFound => {}
    }

    let eps = collect_mdns_endpoints(adb, mdns_eps, peer_ip);
    for addr in &eps.connect {
        match try_adb_connect(adb, *addr) {
            AdbDeviceStatus::Ready(s) => {
                eprintln!("[scrcpy] Auto-connected wireless ADB at {addr}");
                return (AdbDeviceStatus::Ready(s), eps.pairing);
            }
            AdbDeviceStatus::Unauthorized => return (AdbDeviceStatus::Unauthorized, eps.pairing),
            AdbDeviceStatus::NoneFound => {}
        }
    }

    if let Some(ip) = peer_ip {
        let legacy = SocketAddr::new(ip, 5555);
        match try_adb_connect(adb, legacy) {
            AdbDeviceStatus::Ready(s) => {
                eprintln!("[scrcpy] Connected wireless ADB via legacy port {legacy}");
                return (AdbDeviceStatus::Ready(s), eps.pairing);
            }
            AdbDeviceStatus::Unauthorized => return (AdbDeviceStatus::Unauthorized, eps.pairing),
            AdbDeviceStatus::NoneFound => {}
        }
    }

    (AdbDeviceStatus::NoneFound, eps.pairing)
}

pub fn query_recent_apps(
    tools: Option<&ScrcpyTools>,
    peer_ip: Option<IpAddr>,
) -> Vec<(&'static str, &'static str, &'static str)> {
    let Some(tools) = tools else {
        return Vec::new();
    };
    let installed_out = match query_adb_devices_only(&tools.adb) {
        AdbDeviceStatus::Ready(serial) => Command::new(&tools.adb)
            .args(["-s", &serial, "shell", "pm", "list", "packages"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()),
        _ => None,
    };

    if let Some(pkgs) = installed_out {
        let mut matched = Vec::new();
        for app in DEFAULT_APPS {
            let needle = format!("package:{}", app.package);
            if pkgs.lines().any(|l| l.trim() == needle) {
                matched.push((app.id, app.name, app.package));
            }
            if matched.len() >= 4 {
                break;
            }
        }
        if !matched.is_empty() {
            return matched;
        }
    }

    let _ = peer_ip;
    DEFAULT_APPS
        .iter()
        .take(4)
        .map(|a| (a.id, a.name, a.package))
        .collect()
}

pub fn find_app_package(app_id: &str) -> Option<&'static str> {
    DEFAULT_APPS
        .iter()
        .find(|a| a.id == app_id || a.package == app_id)
        .map(|a| a.package)
}

fn has_adb_input_permission(adb: &Path, serial: &str) -> bool {
    Command::new(adb)
        .args(["-s", serial, "shell", "getprop", "persist.security.adbinput"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
        .unwrap_or(false)
}

fn spawn_scrcpy_for_serial(
    tools: &ScrcpyTools,
    serial: &str,
    device_name: &str,
    start_package: Option<&str>,
) -> Result<Child, String> {
    let mut cmd = Command::new(&tools.scrcpy);
    cmd.env("SCRCPY_SERVER_PATH", &tools.scrcpy_server)
        .env("ADB", &tools.adb)
        .args(["-s", serial, "--stay-awake"]);

    if !has_adb_input_permission(&tools.adb, serial) {
        // HyperOS blocks SDK INJECT_EVENTS unless "USB调试(安全设置)" is enabled;
        // UHID simulates physical HID keyboard/mouse directly via /dev/uhid.
        cmd.args(["-K", "-M"]);
    }

    if let Some(pkg) = start_package {
        let app_title = DEFAULT_APPS
            .iter()
            .find(|a| a.package == pkg)
            .map(|a| a.name)
            .unwrap_or(pkg);
        cmd.arg(format!("--window-title={app_title} - {device_name}"));
        cmd.arg("--new-display");
        cmd.arg(format!("--start-app={pkg}"));
    } else {
        cmd.arg(format!("--window-title={device_name} - 妙享桌面 (scrcpy)"));
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("启动 scrcpy 失败: {e}"))
}

pub enum LaunchOutcome {
    Launched(Child),
    Unauthorized(String),
    NeedsPairing(Vec<SocketAddr>),
}

pub fn try_launch_mirror(
    tools: &ScrcpyTools,
    device_name: &str,
    peer_ip: Option<IpAddr>,
    mdns_eps: &AdbServiceEndpoints,
    start_package: Option<&str>,
) -> Result<LaunchOutcome, String> {
    let (status, pairing) = detect_or_connect_adb(&tools.adb, peer_ip, mdns_eps);
    match status {
        AdbDeviceStatus::Ready(serial) => {
            let child = spawn_scrcpy_for_serial(tools, &serial, device_name, start_package)?;
            Ok(LaunchOutcome::Launched(child))
        }
        AdbDeviceStatus::Unauthorized => Ok(LaunchOutcome::Unauthorized(
            "手机尚未授权 ADB 调试：请在手机屏幕弹窗中点击「允许 USB 调试」后重试".into(),
        )),
        AdbDeviceStatus::NoneFound => Ok(LaunchOutcome::NeedsPairing(pairing)),
    }
}

fn zenity_error(msg: &str) {
    let _ = Command::new("zenity")
        .args(["--error", "--title=无线调试配对", "--width=420", "--text", msg])
        .status();
}

pub fn spawn_pairing_and_launch<F>(
    tools: ScrcpyTools,
    device_name: String,
    peer_ip: Option<IpAddr>,
    pairing_addrs: Vec<SocketAddr>,
    start_package: Option<String>,
    on_launched: F,
) -> bool
where
    F: FnOnce(Child) + Send + 'static,
{
    if PAIRING_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return false;
    }

    std::thread::spawn(move || {
        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                PAIRING_ACTIVE.store(false, Ordering::SeqCst);
            }
        }
        let _guard = ResetGuard;

        let pair_result = if let Some(addr) = pairing_addrs.first().copied() {
            let prompt = format!(
                "已自动发现「{device_name}」无线调试配对端口：{addr}\n\n请在手机「设置 -> 更多设置 -> 开发者选项 -> 无线调试 -> 使用配对码配对设备」，并在下方输入 6 位配对码："
            );
            let out = Command::new("zenity")
                .args([
                    "--entry",
                    "--title=无线投屏一键配对",
                    "--width=440",
                    "--text",
                    &prompt,
                ])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    let code = String::from_utf8_lossy(&o.stdout).trim().to_owned();
                    if code.is_empty() {
                        None
                    } else {
                        Some((addr.to_string(), code))
                    }
                }
                _ => None,
            }
        } else {
            let hint_ip = peer_ip
                .map(|ip| format!("{ip}:"))
                .unwrap_or_default();
            let text = format!(
                "未在局域网检测到已配对的「{device_name}」无线调试端口。\n\n请开启手机「开发者选项 -> 无线调试 -> 使用配对码配对设备」，填入页面上显示的 IP:端口 与 6 位配对码\n（若插 USB 数据线开启 USB 调试后点击确定亦可直接连）："
            );
            let out = Command::new("zenity")
                .args([
                    "--forms",
                    "--title=无线投屏配对引导",
                    "--width=460",
                    "--text",
                    &text,
                    "--add-entry=IP地址与端口 (如 192.168.1.2:37891)",
                    "--add-entry=6位配对码",
                ])
                .output();
            let _ = hint_ip;
            match out {
                Ok(o) if o.status.success() => {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let mut parts = s.trim().split('|');
                    let addr = parts.next().unwrap_or("").trim().to_owned();
                    let code = parts.next().unwrap_or("").trim().to_owned();
                    if !addr.is_empty() && !code.is_empty() {
                        Some((addr, code))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };

        let Some((pair_addr, pair_code)) = pair_result else {
            return;
        };

        let pair_out = Command::new(&tools.adb)
            .args(["pair", &pair_addr, &pair_code])
            .output();
        match pair_out {
            Ok(o) if o.status.success() => {
                eprintln!("[scrcpy] Paired wireless ADB at {pair_addr}");
            }
            Ok(o) => {
                let err = format!(
                    "无线调试配对失败：\n{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
                zenity_error(err.trim());
                return;
            }
            Err(e) => {
                zenity_error(&format!("调用 adb pair 失败：{e}"));
                return;
            }
        }

        // Wait briefly for Android to publish `_adb-tls-connect._tcp` after pairing
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut connected_serial = None;
        while Instant::now() < deadline {
            let (status, _) =
                detect_or_connect_adb(&tools.adb, peer_ip, &AdbServiceEndpoints::default());
            if let AdbDeviceStatus::Ready(serial) = status {
                connected_serial = Some(serial);
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }

        let Some(serial) = connected_serial else {
            zenity_error("配对成功，但未能自动连上「无线调试」连接端口，请确认手机「无线调试」开关已保持开启后再次点击「妙享桌面」。");
            return;
        };

        match spawn_scrcpy_for_serial(&tools, &serial, &device_name, start_package.as_deref()) {
            Ok(child) => on_launched(child),
            Err(e) => zenity_error(&e),
        }
    });

    true
}

fn parse_target_ip_and_addr(raw: &str) -> (Option<IpAddr>, Option<SocketAddr>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None);
    }
    if let Ok(sock) = trimmed.parse::<SocketAddr>() {
        return (Some(sock.ip()), Some(sock));
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return (Some(ip), None);
    }
    (None, None)
}

pub fn spawn_add_device_dialog<F>(
    extra_mdns: AdbServiceEndpoints,
    on_refresh: F,
) -> bool
where
    F: FnOnce(Option<IpAddr>) + Send + 'static,
{
    if ADD_DEVICE_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return false;
    }

    std::thread::spawn(move || {
        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                ADD_DEVICE_ACTIVE.store(false, Ordering::SeqCst);
            }
        }
        let _guard = ResetGuard;

        let adb_ips = known_adb_peer_ips();
        let hint_line = if let Some(ip) = adb_ips
            .first()
            .copied()
            .or_else(|| extra_mdns.connect.first().map(|a| a.ip()))
        {
            format!("\n\n检测到局域网手机候选 IP：{ip}（可直接点击「确定」立即触发探测）")
        } else {
            String::new()
        };

        let text = format!(
            "Linux 版不支持手机相机扫描小米加密二维码。\n\n请按以下方式自动发现设备：\n1. 电脑与手机连接同一 Wi-Fi 并登录同一小米账号\n2. 手机保持亮屏解锁并开启「小米互传 / 互联互通」\n\n若因路由器隔离或息屏未搜到，可输入手机局域网 IP 定向探测（留空点确定将立即重新扫描）：{hint_line}"
        );

        let out = Command::new("zenity")
            .args([
                "--forms",
                "--title=添加 / 搜索小米设备",
                "--width=480",
                "--text",
                &text,
                "--add-entry=手机 IP 或 IP:端口（可选，如 192.168.1.8）",
                "--add-entry=无线调试 6 位配对码（可选，仅配对时填写）",
            ])
            .output();

        let Ok(o) = out else {
            on_refresh(None);
            return;
        };
        if !o.status.success() {
            return;
        }

        let stdout = String::from_utf8_lossy(&o.stdout);
        let mut parts = stdout.trim().split('|');
        let target_raw = parts.next().unwrap_or("").trim();
        let pair_code = parts.next().unwrap_or("").trim();
        let (ip_opt, sock_opt) = parse_target_ip_and_addr(target_raw);

        if !target_raw.is_empty() && ip_opt.is_none() {
            zenity_error(&format!("无法识别输入的 IP 或端口：「{target_raw}」"));
            on_refresh(None);
            return;
        }

        if !pair_code.is_empty() {
            if let (Some(tools), Some(sock)) = (resolve_tools(), sock_opt) {
                match Command::new(&tools.adb)
                    .args(["pair", &sock.to_string(), pair_code])
                    .output()
                {
                    Ok(p) if p.status.success() => {
                        let _ = detect_or_connect_adb(&tools.adb, ip_opt, &extra_mdns);
                        let _ = Command::new("zenity")
                            .args([
                                "--info",
                                "--title=无线调试配对成功",
                                "--width=380",
                                "--text",
                                &format!("已完成 {sock} 无线调试配对，并触发设备搜索。"),
                            ])
                            .status();
                    }
                    Ok(p) => {
                        let err = format!(
                            "无线调试配对失败：\n{}{}",
                            String::from_utf8_lossy(&p.stdout),
                            String::from_utf8_lossy(&p.stderr)
                        );
                        zenity_error(err.trim());
                    }
                    Err(e) => zenity_error(&format!("调用 adb pair 失败：{e}")),
                }
            } else if sock_opt.is_none() {
                zenity_error("填写 6 位配对码时，请在第一栏填写「IP:配对端口」（如 192.168.1.8:37891）。");
            }
        } else if let (Some(tools), Some(sock)) = (resolve_tools(), sock_opt) {
            let _ = try_adb_connect(&tools.adb, sock);
        }

        on_refresh(ip_opt);
    });

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_devices_states() {
        let ready = "List of devices attached\nabcd1234\tdevice usb:1-1\n";
        assert_eq!(
            parse_adb_devices(ready),
            AdbDeviceStatus::Ready("abcd1234".into())
        );

        let unauth = "List of devices attached\nabcd1234\tunauthorized\n";
        assert_eq!(parse_adb_devices(unauth), AdbDeviceStatus::Unauthorized);

        let empty = "List of devices attached\n\n";
        assert_eq!(parse_adb_devices(empty), AdbDeviceStatus::NoneFound);
    }

    #[test]
    fn parses_adb_mdns_services_output() {
        let out = "List of discovered mdns services\n\
adb-501b74b8-abc\t_adb-tls-connect._tcp\t192.168.1.2:41234\n\
adb-501b74b8-pair\t_adb-tls-pairing._tcp\t192.168.1.2:37891\n";
        let eps = parse_adb_mdns_services(out);
        assert_eq!(eps.connect, vec!["192.168.1.2:41234".parse().unwrap()]);
        assert_eq!(eps.pairing, vec!["192.168.1.2:37891".parse().unwrap()]);
    }

    #[test]
    fn resolves_known_app_package() {
        assert_eq!(find_app_package("app-gallery"), Some("com.miui.gallery"));
        assert_eq!(find_app_package("com.miui.notes"), Some("com.miui.notes"));
        assert_eq!(find_app_package("unknown"), None);
    }

    #[test]
    fn parses_adb_peer_ips_from_devices_and_mdns() {
        let devs = "List of devices attached\n192.168.1.8:35201\tdevice\n127.0.0.1:5555\tdevice\n";
        let mdns = "adb-1\t_adb-tls-connect._tcp\t192.168.1.9:41234\nadb-2\t_adb-tls-pairing._tcp\t192.168.1.8:37891\n";
        let ips = parse_adb_peer_ips(devs, mdns);
        assert_eq!(
            ips,
            vec![
                "192.168.1.8".parse::<IpAddr>().unwrap(),
                "192.168.1.9".parse::<IpAddr>().unwrap(),
            ]
        );
        assert_eq!(
            parse_target_ip_and_addr("192.168.1.8"),
            (Some("192.168.1.8".parse().unwrap()), None)
        );
        assert_eq!(
            parse_target_ip_and_addr("192.168.1.8:37891"),
            (
                Some("192.168.1.8".parse().unwrap()),
                Some("192.168.1.8:37891".parse().unwrap())
            )
        );
    }
}
