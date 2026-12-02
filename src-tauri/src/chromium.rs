//! Chromium 进程管理。
//!
//! 目标：不再依赖 WebView2，直接跑一个真正的 Chromium 浏览器进程，
//! 通过 CDP（Chrome DevTools Protocol）控制它，再用 Win32 `SetParent`
//! 把它的窗口嵌进我们自己的无边框窗口里。
//!
//! 为什么这么做：Tauri/wry 的定位就是"不打包浏览器内核"，
//! Windows 上绑死 WebView2。想要真 Chromium 又不想被 WebView2 的
//! 安装状态 / 版本 / 策略左右，只能自己拉起一个浏览器进程。

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// 启动时的可调参数。
#[derive(Debug, Clone)]
pub struct ChromiumConfig {
    /// 浏览器可执行文件
    pub exe: PathBuf,
    /// 独立 user-data-dir（必须独立，否则会和用户自己的 Chrome 抢单例）
    pub user_data_dir: PathBuf,
    /// 远程调试端口；0 表示让 Chromium 自己挑（读 DevToolsActivePort 得知）
    pub port: u16,
    /// 首个页面地址
    pub start_url: String,
    /// 窗口初始尺寸
    pub width: u32,
    pub height: u32,
}

impl ChromiumConfig {
    pub fn new(exe: impl Into<PathBuf>, user_data_dir: impl Into<PathBuf>, start_url: impl Into<String>) -> Self {
        Self {
            exe: exe.into(),
            user_data_dir: user_data_dir.into(),
            port: 0,
            start_url: start_url.into(),
            width: 1360,
            height: 880,
        }
    }
}

/// 进程句柄 + 协商出来的连接信息。
pub struct ChromiumProc {
    pub child: Child,
    pub pid: u32,
    pub port: u16,
    /// `ws://127.0.0.1:<port>/devtools/browser/<uuid>`
    pub ws_browser: String,
}

/// 找可用的 Chromium 系浏览器。
///
/// 优先级：内置 `chromium/` 目录 → Chrome → Chromium → Edge。
/// 内置优先，因为免安装包会把一份 Chromium 一起打进去，
/// 这样表现最可控（不受用户浏览器版本、企业策略、扩展影响）。
pub fn locate_chromium(app_root: &Path) -> Option<PathBuf> {
    // ——— 1. 随包内置（发布时放这里） ———
    let bundled = app_root.join("chromium");
    for name in ["chrome.exe", "chromium.exe", "headless_shell.exe"] {
        let p = bundled.join(name);
        if p.is_file() {
            return Some(p);
        }
    }

    // ——— 2. 系统已装 ———
    let mut candidates: Vec<PathBuf> = Vec::new();

    for env in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env) {
            let base = PathBuf::from(base);
            candidates.push(base.join("Google/Chrome/Application/chrome.exe"));
            candidates.push(base.join("Chromium/Application/chrome.exe"));
            candidates.push(base.join("Microsoft/Edge/Application/msedge.exe"));
        }
    }

    // ——— 3. PATH 兜底 ———
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["chrome.exe", "chromium.exe", "msedge.exe"] {
                let p = dir.join(name);
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// 拉起 Chromium 并等它把 CDP 端口开出来。
pub fn spawn(cfg: &ChromiumConfig, log_dir: &Path) -> Result<ChromiumProc, String> {
    if !cfg.exe.is_file() {
        return Err(format!("找不到 Chromium 可执行文件：{}", cfg.exe.display()));
    }
    std::fs::create_dir_all(&cfg.user_data_dir)
        .map_err(|e| format!("建 user-data-dir 失败：{e}"))?;
    std::fs::create_dir_all(log_dir).map_err(|e| format!("建日志目录失败：{e}"))?;

    // DevToolsActivePort 里写的是 Chromium 实际选中的端口。
    // 每次启动先删掉，避免读到上一次的陈旧值。
    let port_file = cfg.user_data_dir.join("DevToolsActivePort");
    let _ = std::fs::remove_file(&port_file);

    let log_path = log_dir.join("chromium.log");
    let log = std::fs::File::create(&log_path).map_err(|e| format!("建 chromium.log 失败：{e}"))?;
    let log_err = log.try_clone().map_err(|e| format!("复制日志句柄失败：{e}"))?;

    let mut cmd = Command::new(&cfg.exe);

    // 端口：0 让 Chromium 自己挑，避免和别的调试实例撞车
    cmd.arg(format!("--remote-debugging-port={}", cfg.port));
    cmd.arg(format!("--user-data-dir={}", cfg.user_data_dir.display()));

    // —— 窗口形态：无边框 app 模式，这样它自己不带地址栏，
    //    嵌入后看起来就是我们的应用界面 ——
    cmd.arg(format!("--app={}", cfg.start_url));
    cmd.arg(format!("--window-size={},{}", cfg.width, cfg.height));

    // —— 去掉一切"这是浏览器"的痕迹 ——
    cmd.arg("--no-first-run");
    cmd.arg("--no-default-browser-check");
    cmd.arg("--disable-features=Translate,MediaRouter,OptimizationHints");
    cmd.arg("--disable-component-update");
    cmd.arg("--disable-background-networking");
    cmd.arg("--disable-sync");
    cmd.arg("--disable-breakpad");
    cmd.arg("--metrics-recording-only");

    // 本机内核页面是 http://127.0.0.1，按 Chromium 的判定属于"不安全来源"，
    // 但我们的页面本身要跑 ES module + ws，加这个省掉一堆 warning。
    cmd.arg("--allow-running-insecure-content");

    // 别让它偷偷起一个可见的调试横幅
    cmd.arg("--silent-launch");

    cmd.stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));

    // 别弹控制台窗口
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("启动 Chromium 失败：{e}"))?;
    let pid = child.id();
    eprintln!("[nexus] chromium::spawn 已 fork pid={pid}，开始等 DevToolsActivePort");

    // ——— 等 DevToolsActivePort 出现 ———
    // 文件内容是两行：端口、浏览器路径。
    //
    // 但**远端调试端口有开关**：新版 Chrome/Edge 只有当 user-data-dir 是
    // 全新目录时才愿意开（防"调试端口劫持已登录 profile"），而且企业策略
    // 也可能整条禁掉。所以这里双路探测：先看 DevToolsActivePort，同时
    // 直接试探 9222..9240 与 0（随机）区间，哪一个先应答 /json/version 就用哪个。
    let deadline = Instant::now() + Duration::from_secs(40);
    let mut port: u16 = 0;
    let mut ticks: u32 = 0;

    while Instant::now() < deadline {
        ticks += 1;
        if let Ok(text) = std::fs::read_to_string(&port_file) {
            if let Some(first) = text.lines().next() {
                if let Ok(p) = first.trim().parse::<u16>() {
                    if p > 0 {
                        port = p;
                        break;
                    }
                }
            }
        }
        if let Some(p) = probe_common_ports() {
            port = p;
            break;
        }
        // 每 2 秒打一次进度，别让用户对着黑屏干等
        if ticks % 10 == 0 {
            let exists = port_file.is_file();
            let alive = crate::chromium::pid_alive(pid);
            eprintln!(
                "[nexus] 等 DevToolsActivePort… {}s 文件={} chrome存活={}",
                ticks / 5,
                exists,
                alive
            );
            if !alive {
                let tail = tail_of(&log_path, 12);
                return Err(format!(
                    "Chromium 进程在报出调试端口之前就退出了（pid={pid}）。日志尾部：\n{tail}"
                ));
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    if port == 0 {
        let tail = tail_of(&log_path, 12);
        return Err(format!(
            "Chromium 40 秒内没有报出调试端口（pid={pid}）。日志尾部：\n{tail}"
        ));
    }
    eprintln!("[nexus] chromium 调试端口 = {port}");

    // ——— 取 browser 级 WebSocket 地址 ———
    let ws_browser = fetch_browser_ws(port).map_err(|e| {
        let tail = tail_of(&log_path, 12);
        format!("调试端口 {port} 已开，但取 /json/version 失败：{e}\n日志尾部：\n{tail}")
    })?;

    Ok(ChromiumProc {
        child,
        pid,
        port,
        ws_browser,
    })
}

/// `GET /json/version` → `webSocketDebuggerUrl`
fn fetch_browser_ws(port: u16) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    // 不用 reqwest 是为了少一条异步链路；这是个一次性的极小请求。
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match TcpStream::connect_timeout(
            &format!("127.0.0.1:{port}").parse().map_err(|e| format!("{e}"))?,
            Duration::from_millis(800),
        ) {
            Ok(mut s) => {
                let req = format!(
                    "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
                );
                if s.write_all(req.as_bytes()).is_ok() {
                    // Chromium 的 DevTools HTTP 是 chunked，而且没有 Content-Length，
                    // 用 `read_to_string` 会一直阻塞到对端超时（表现为"端口已就绪但
                    // spawn 永远不返回"）。这里给读操作加个硬超时，读到能解析为止。
                    let _ = s.set_read_timeout(Some(Duration::from_millis(900)));
                    let mut raw = Vec::new();
                    let mut tmp = [0u8; 4096];
                    loop {
                        match s.read(&mut tmp) {
                            Ok(0) => break,
                            Ok(n) => {
                                raw.extend_from_slice(&tmp[..n]);
                                // 已经拿到完整 JSON 就立刻返回，不等对端关连接
                                let sniff = String::from_utf8_lossy(&raw);
                                if sniff.contains("webSocketDebuggerUrl") && sniff.contains('}') {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    let mut buf = String::from_utf8_lossy(&raw).into_owned();
                    // 兼容 chunked：去掉十六进制长度行再解析
                    if buf.to_ascii_lowercase().contains("transfer-encoding: chunked") {
                        buf = dechunk(&buf);
                    }
                    eprintln!("[nexus] /json/version 读回 {}B，尝试解析 ws", buf.len());
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(body_of(&buf)) {
                        if let Some(ws) = v.get("webSocketDebuggerUrl").and_then(|x| x.as_str()) {
                            return Ok(ws.to_string());
                        }
                    }
                    eprintln!(
                        "[nexus] 解析失败 body={:?}",
                        body_of(&buf).chars().take(160).collect::<String>()
                    );
                }
            }
            Err(_) => {}
        }
        if Instant::now() >= deadline {
            return Err("连接被拒".into());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// 试探一批常见调试端口，谁先应答 `/json/version` 就用谁。
///
/// Chromium 在 `--remote-debugging-port=0` 下本应写 DevToolsActivePort，
/// 但部分发行版/策略会把该文件藏起来或干脆不开端口；直接探端口更稳。
fn probe_common_ports() -> Option<u16> {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    for p in [9222u16, 9223, 9224, 9225, 9226, 9229, 9333] {
        let addr: SocketAddr = match format!("127.0.0.1:{p}").parse() {
            Ok(a) => a,
            Err(_) => continue,
        };
        let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(120)) else {
            continue;
        };
        let _ = s.set_read_timeout(Some(Duration::from_millis(400)));
        let req = format!("GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\nConnection: close\r\n\r\n");
        if s.write_all(req.as_bytes()).is_err() {
            continue;
        }
        let mut buf = String::new();
        let _ = s.read_to_string(&mut buf);
        if buf.contains("webSocketDebuggerUrl") {
            return Some(p);
        }
    }
    None
}

fn body_of(http: &str) -> &str {
    match http.find("\r\n\r\n") {
        Some(i) => &http[i + 4..],
        None => http,
    }
}

/// 把 chunked 传输的编码拆掉：每块前面是一行十六进制长度，
/// Chromium 的 DevTools HTTP 接口会用它，直接 serde 解析会失败。
fn dechunk(http: &str) -> String {
    let (head, body) = match http.find("\r\n\r\n") {
        Some(i) => (&http[..i + 4], &http[i + 4..]),
        None => return http.to_string(),
    };
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    loop {
        let Some(nl) = rest.find("\r\n") else { break };
        let size_str = rest[..nl].trim();
        let size = usize::from_str_radix(size_str.split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        let start = nl + 2;
        let end = (start + size).min(rest.len());
        out.push_str(&rest[start..end]);
        rest = if end + 2 <= rest.len() { &rest[end + 2..] } else { "" };
        if rest.is_empty() {
            break;
        }
    }
    format!("{head}{out}")
}

/// 进程是否还活着。Windows 上用 OpenProcess + GetExitCodeProcess 判 STILL_ACTIVE。
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut code = 0u32;
            let ok = GetExitCodeProcess(h, &mut code).is_ok();
            let _ = CloseHandle(h);
            ok && code == STILL_ACTIVE.0 as u32
        }
    }
    #[cfg(not(windows))]
    {
        std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
}

fn tail_of(path: &Path, n: usize) -> String {
    match std::fs::read_to_string(path) {
        Ok(t) => {
            let lines: Vec<&str> = t.lines().collect();
            let start = lines.len().saturating_sub(n);
            lines[start..].join("\n")
        }
        Err(_) => "(无日志)".into(),
    }
}

impl ChromiumProc {
    /// 温柔关闭：先让 Chromium 自己退，超时再杀进程树。
    pub fn shutdown(&mut self) {
        // Windows 上 Chromium 会 fork 一堆子进程。
        // 只杀主进程会留下僵尸 renderer，所以一律杀树。
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &self.pid.to_string(), "/T", "/F"])
                .creation_flags_no_window()
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}

#[cfg(windows)]
impl NoWindow for Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        self.creation_flags(CREATE_NO_WINDOW)
    }
}
