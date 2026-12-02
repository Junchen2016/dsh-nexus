// Nexus Harness · Rust 外壳（Tauri 2 + WebView2）
// ============================================================================
// 为什么用 Rust：
//   · 外壳只需要"派生 Node 内核 / 探活 / 收尸 / 注入 UI"，这是纯 IO 型工作，
//     Rust 侧的常驻内存 ≈ 8MB，冷启动远快于 Electron 的 200MB+ 初始化。
//   · WebView2 由系统提供（本机 158.0.4370.45），不打包 Chromium，安装包从
//     ~250MB 掉到 ~5MB。
//
// 职责边界（与 DSH 内核不重叠，插件体系原样保留）：
//   1. 拉起 dsh 内核（Node 24 自带 runtime），抓 token URL，轮询探活
//   2. 窗口无边框 + 自绘标题栏（tauri.conf.json decorations:false）
//   3. 皮肤与壳层 UI 通过 initialization_script 注入（src/inject.js）
//   4. 设置持久化（内存 + JSON 落盘），变更即时广播给页面
//
// 端口：33279 被 DSH Desktop 占用，Nexus 从 33280 起自动找空闲口。

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows: 子进程不申请控制台窗口（否则 node.exe 会挂一个 conhost 在任务管理器里）
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
use std::sync::Mutex;

/// 首次启动时，「同意条款」页点了同意就把它置 true，等待线程据此放行。
static CONSENT_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// 启动页关闭 → 主窗口建好之间，进程不许因为「没有窗口」而退出。
static BOOTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

mod chromium;
mod cdp;
#[cfg(windows)]
mod chromium_host;


use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

// ── 免安装版：选路径 / 桌面快捷方式 ──────────────────────────────────────────
use tauri_plugin_dialog::{DialogExt, FilePath};

// ── 发现配置 ────────────────────────────────────────────────────────────────

const PORT_BASE: u16 = 33280;
const TITLEBAR_H: u32 = 44;
/// 等内核吐出带 token 的 URL 的总时长。
/// 首启动可能很慢：WebView2 预热的机器、杀软首扫、冷盘 IO 都会拖到 20s+。
const KERNEL_TIMEOUT_SECS: u64 = 60;
/// 端口已监听但 stdout 未吐 URL 时，额外轮询 303 Location 的秒数
const KERNEL_PROBE_SECS: u64 = 25;

/// 相对安装根，dsh 内核包的入口 bin.js
const DSH_ENTRY_REL: &str = "resources/app/dsh/node_modules/@deepseek-ai/dsh/lib/bin.js";
/// 相对安装根，官方桌面版的 host 入口。走它才能拿到 desktop profile 的全部插件，
/// 并通过 IPC（process.send）拿到带 token 的 URL —— 这是官方自己的通道。
const DESKTOP_HOST_REL: &str =
    "resources/app/dsh/node_modules/@deepseek-ai/dsh-desktop-host/lib/index.js";
/// 相对安装根，DSH 自带 node 的运行时节点的根（含 node/bin/node.exe）
const BUNDLED_RUNTIME_REL: &str = "resources/runtime/primary-runtime";
/// 相对安装根，DSH 自带 node 运行时
const BUNDLED_NODE_REL: &str =
    "resources/runtime/primary-runtime/dependencies/node/bin/node.exe";

/// DSH 安装根候选（按优先级）。NEXUS_DSH_ROOT 环境变量永远排第一。
fn dsh_root_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();

    if let Ok(v) = std::env::var("NEXUS_DSH_ROOT") {
        if !v.trim().is_empty() {
            out.push(PathBuf::from(v));
        }
    }

    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let pf86 =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());

    for base in [&local, &pf, &pf86] {
        if base.is_empty() {
            continue;
        }
        for name in [
            "Programs/DeepSeek Harness",
            "DeepSeek Harness",
            "Programs/DeepSeekHarness",
            "Programs/dsh",
            "DeepSeekHarness",
            "dsh",
        ] {
            out.push(PathBuf::from(base).join(name));
        }
    }

    // 便携版常见位置
    for drive in ['C', 'D', 'E', 'F', 'G', 'H', 'K'] {
        for rel in ["dshlujin", "DeepSeek Harness", "DeepSeekHarness", "dsh"] {
            out.push(PathBuf::from(format!(r"{drive}:\{rel}")));
        }
    }
    out
}

/// 找到安装根：该目录下存在 DSH_ENTRY_REL
fn locate_dsh_root() -> Option<PathBuf> {
    // 用户手动指定优先（免安装包首启会引导选路径）
    if let Ok(v) = std::env::var("NEXUS_DSH_ROOT") {
        let p = PathBuf::from(v.trim());
        if p.join(DSH_ENTRY_REL).exists() {
            return Some(p);
        }
    }
    dsh_root_candidates()
        .into_iter()
        .find(|p| p.join(DSH_ENTRY_REL).exists())
}

/// 校验一个路径是不是 DSH 安装根（含 resources/app/dsh/node_modules/@deepseek-ai/dsh）
fn is_dsh_root(p: &Path) -> bool {
    p.join(DSH_ENTRY_REL).exists()
}

/// 官方的 profile 目录：`<DSH_HOME>/profiles/<name>`。
/// DSH_HOME 默认 `%USERPROFILE%\.dsh`，可用 DSH_HOME 环境变量覆盖（与 dsh 自身一致）。
fn profile_dir(name: &str) -> PathBuf {
    home_root().join("profiles").join(name)
}

/// 当前生效的 DSH_HOME 根目录。
///
/// 解析顺序：进程环境 `DSH_HOME` → `~/.dsh`。
/// Nexus 走「独立 home」时，是自己往子进程里设好 `DSH_HOME` 的，
/// 所以这里读环境变量就够了，不需要另存一份。
fn home_root() -> PathBuf {
    std::env::var("DSH_HOME")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let up = std::env::var("USERPROFILE").unwrap_or_default();
            PathBuf::from(up).join(".dsh")
        })
}

/// Nexus 自己的独立 home —— 与官方 `~/.dsh` 完全隔离，
/// 这样免安装包不会带出上一位用户的工作区、会话记录和登录态。
fn nexus_home_default() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let up = std::env::var("USERPROFILE").unwrap_or_default();
            PathBuf::from(up).join("AppData").join("Local")
        });
    base.join("DSH Nexus").join("dsh-home")
}

/// 把官方 profile（含已装插件清单）克隆成一份可用的种子 profile。
///
/// 只复制「能跑起来」的东西：`package.json`、`cordis.yml`、`cordis.patch.yml`、
/// 从官方 profile 播种一份自己的：**只带插件代码，不带任何用户状态**。
///
/// 带过去的只有 `package.json` / `cordis*.yml` / `pnpm-workspace.yaml` 以及
/// `node_modules`（插件实体）。不复制的东西就是「别人的东西」：
///
/// - `data/`（会话、工作区、项目文件）
/// - `sessions/`、`history/`、`workspaces/`
/// - `.dsh-market/`、`.dsh-workbench/`、`.plugin-manager/`
/// - `credentials.yaml`、`.anonymous-user-id` 一类账号痕迹
///
/// 这样免安装包发出去，用户第一次打开看到的是全新环境，不是作者的桌面。
fn seed_profile_from(dst: &Path) -> Result<bool, String> {
    let dst_pkg = dst.join("package.json");
    if dst_pkg.is_file() {
        return Ok(false);
    }
    let src = default_official_profile();
    let Some(src) = src else {
        return Ok(false);
    };
    if !src.join("package.json").is_file() {
        return Ok(false);
    }
    std::fs::create_dir_all(dst).map_err(|e| format!("创建 profile 目录失败：{e}"))?;

    // 先铺 node_modules，插件才有实体；失败不致命，后面可以按需重装。
    let src_nm = src.join("node_modules");
    if src_nm.is_dir() {
        let _ = copy_tree(&src_nm, &dst.join("node_modules"));
    }
    for f in [
        "package.json",
        "cordis.yml",
        "cordis.patch.yml",
        "pnpm-workspace.yaml",
    ] {
        let from = src.join(f);
        if from.is_file() {
            std::fs::copy(&from, dst.join(f))
                .map_err(|e| format!("复制 {f} 失败：{e}"))?;
        }
    }
    Ok(true)
}

/// 从 profile 里抹掉可能从别处带过来的用户状态。
///
/// 播种时代码层面已经排除了这些目录，但用户可能把整个 `~/.dsh` 拷进来，
/// 或者之前用旧版本跑过（旧版是整目录复制的）。每次启动顺手清一遍，
/// 保证「工作区 / 会话历史 / 账号」永远是本机自己产生的。
fn scrub_user_state(profile: &Path) {
    const STATE_DIRS: &[&str] = &[
        "data",
        "sessions",
        "history",
        "workspaces",
        ".dsh-market",
        ".dsh-workbench",
        ".plugin-manager",
        "logs",
        "cache",
    ];
    for name in STATE_DIRS {
        let p = profile.join(name);
        if !p.exists() {
            continue;
        }
        // 用 rename 到临时名再删：Windows 上目录里若有正被占用的文件，
        // 直接 remove_dir_all 会失败并留下半截；rename 通常能过。
        let tmp = profile.join(format!(".nx-scrub-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        if std::fs::rename(&p, &tmp).is_ok() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
    }
}

/// 官方桌面版固定的 profile 位置：`~/.dsh/profiles/desktop`
fn default_official_profile() -> Option<PathBuf> {
    let up = std::env::var("USERPROFILE").ok()?;
    let p = PathBuf::from(up).join(".dsh").join("profiles").join("desktop");
    if p.join("package.json").is_file() {
        Some(p)
    } else {
        None
    }
}

/// 桌面 profile 是否可用（存在 package.json）
fn desktop_profile() -> Option<PathBuf> {
    let p = profile_dir("desktop");
    if p.join("package.json").is_file() {
        Some(p)
    } else {
        None
    }
}

/// 找 node：优先 DSH 自带 bundled node，其次系统 PATH 上的 node
fn locate_node(dsh_root: Option<&Path>) -> Option<PathBuf> {
    if let Some(root) = dsh_root {
        let p = root.join(BUNDLED_NODE_REL);
        if p.exists() {
            return Some(p);
        }
        // 有些版本 node 放在别处：扫一级子目录兜底
        let runtime = root.join("resources/runtime");
        if let Ok(entries) = std::fs::read_dir(&runtime) {
            for e in entries.flatten() {
                let cand = e.path().join("dependencies/node/bin/node.exe");
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
    }

    // PATH 上的 node
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let cand = dir.join(if cfg!(windows) { "node.exe" } else { "node" });
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    for root in [
        r"C:\Program Files\nodejs\node.exe",
        r"C:\Program Files (x86)\nodejs\node.exe",
    ] {
        if Path::new(root).is_file() {
            return Some(PathBuf::from(root));
        }
    }
    None
}

// ── 状态 ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Default)]
pub struct KernelInfo {
    pub url: String,
    pub port: u16,
    pub pid: u32,
    pub reused: bool,
}

#[derive(Debug, Default)]
struct Kernel {
    child: Option<Child>,
    info: KernelInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinSettings {
    pub skin: String,
    pub density: String,
    pub radius: f64,
    pub font_scale: f64,
    #[serde(default)]
    pub font: String,
    #[serde(default = "one")]
    pub glow: f64,
    #[serde(default = "motion_full")]
    pub motion: String,
    #[serde(default = "material_liquid")]
    pub material: String,
    /// 底部状态栏：默认关闭，开关收在「外观 → 状态栏」
    #[serde(default)]
    pub show_status_bar: bool,
    /// 独立 home：true（默认）= 用 Nexus 自己的干净数据目录，
    /// false = 直接用官方 `~/.dsh`（能看到官方桌面版的工作区与账号）。
    #[serde(default = "bool_true")]
    pub isolated_home: bool,
    /// 自定义 DSH_HOME 路径，留空则用 `%LOCALAPPDATA%\DSH Nexus\dsh-home`
    #[serde(default)]
    pub dsh_home: String,
    /// 已在桌面创建过快捷方式（免安装版不会自动再弹一次）
    #[serde(default)]
    pub shortcut_done: bool,
    /// 自定义 DSH 安装根，留空则自动探测（免安装包首次启动时由用户选）
    #[serde(default)]
    pub dsh_root: String,
    /// 渲染内核：`webview2`（Tauri 默认，轻）或 `chromium`（真 Chromium，可嵌入、可自定）。
    /// 切换后需要重启窗口——两条路径的窗口层实现完全不同。
    #[serde(default = "engine_webview2")]
    pub engine: String,
    /// Chromium 可执行文件路径，留空则自动探测（内置 → Chrome → Chromium → Edge）
    #[serde(default)]
    pub chromium_path: String,
    /// Chromium user-data-dir，留空则用 `%LOCALAPPDATA%\DSH Nexus\chromium`
    #[serde(default)]
    pub chromium_profile: String,
}

fn bool_true() -> bool { true }

fn engine_webview2() -> String { "webview2".into() }

fn one() -> f64 { 1.0 }
fn motion_full() -> String { "full".into() }
fn material_liquid() -> String { "liquid".into() }

impl Default for SkinSettings {
    fn default() -> Self {
        SkinSettings {
            skin: "aurora".into(),
            density: "cozy".into(),
            radius: 1.0,
            font_scale: 1.0,
            font: String::new(),
            glow: 1.0,
            motion: motion_full(),
            material: material_liquid(),
            show_status_bar: false,
            isolated_home: true,
            dsh_home: String::new(),
            shortcut_done: false,
            dsh_root: String::new(),
            engine: engine_webview2(),
            chromium_path: String::new(),
            chromium_profile: String::new(),
        }
    }
}

pub struct AppState {
    root: PathBuf,
    ui: PathBuf,
    data: PathBuf,
    kernel: Mutex<Kernel>,
    settings: Mutex<SkinSettings>,
}

impl AppState {
    fn new() -> Self {
        // CARGO_MANIFEST_DIR = .../NEXUS/src-tauri，项目根是它的父目录
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("src-tauri must live under the project root")
            .to_path_buf();
        let ui = root.join("ui");
        let data = root.join("data");
        let _ = std::fs::create_dir_all(&data);
        let sp = settings_path(&data);
        let settings = read_settings(&data).unwrap_or_default();
        eprintln!(
            "[nexus] 设置文件 = {}  engine = {}",
            sp.display(),
            settings.engine
        );
        AppState {
            root,
            ui,
            data,
            kernel: Mutex::new(Kernel::default()),
            settings: Mutex::new(settings),
        }
    }
}

fn settings_path(data: &Path) -> PathBuf {
    data.join("settings.json")
}

fn read_settings(data: &Path) -> Option<SkinSettings> {
    let raw = std::fs::read_to_string(settings_path(data)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_settings(data: &Path, s: &SkinSettings) {
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(settings_path(data), json);
    }
}

/// spawn_kernel 早于 AppState 可用（setup 里就要拉内核），
/// 所以这里按 exe 所在的项目根再算一次 settings 路径。
fn read_settings_or_default() -> SkinSettings {
    let root = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .or_else(|| std::env::var("CARGO_MANIFEST_DIR").ok().map(|d| PathBuf::from(d).join("..")));
    let Some(root) = root else {
        return SkinSettings::default();
    };
    read_settings(&root.join("data")).unwrap_or_default()
}

// ── 内核派生 ────────────────────────────────────────────────────────────────

fn find_free_port(start: u16) -> u16 {
    for port in start..start + 40 {
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    start
}

/// 安装根下的 dsh 运行时目录 —— 也就是官方 Electron 主进程里的 `resources.dsh`：
/// `join(app.getAppPath(), "dsh")` == `<install>/resources/app/dsh`。
fn dsh_runtime_dir(dsh_root: &Path) -> PathBuf {
    dsh_root.join("resources").join("app").join("dsh")
}

fn dsh_entry(dsh_root: &Path) -> PathBuf {
    dsh_root.join(DSH_ENTRY_REL)
}

/// 派生 dsh 内核并拿到带 token 的 URL。
///
/// 优先走官方桌面版的 host 入口（`dsh-desktop-host`）：它加载 `desktop` profile，
/// 因此用户桌面版里装的全部插件都会照常带过来；它同时也会打印 URL 那一行。
/// 机器上没有 desktop profile 时，退回 `dsh web`（web profile）。
/// 计算本次启动该用哪个 DSH_HOME。
///
/// - `isolated_home = true`（默认）：用 Nexus 自己的目录，并在里面播种一份
///   官方 profile（只带插件实体，不带 data/sessions/credentials）→ 免安装包干净。
/// - `isolated_home = false`：原样用 `~/.dsh`，等于完全共享官方桌面版的数据。
fn resolve_home(settings: &SkinSettings) -> Result<Option<PathBuf>, String> {
    if !settings.isolated_home {
        return Ok(None);
    }
    let home = if settings.dsh_home.trim().is_empty() {
        nexus_home_default()
    } else {
        PathBuf::from(settings.dsh_home.trim())
    };
    std::fs::create_dir_all(&home).map_err(|e| format!("创建 DSH_HOME 失败：{e}"))?;
    let profile = home.join("profiles").join("desktop");
    seed_profile_from(&profile)?;
    scrub_user_state(&profile);
    Ok(Some(home))
}

fn spawn_kernel(log_dir: &Path) -> Result<(KernelInfo, Child), String> {
    let settings = read_settings_or_default();
    // 关键：把 DSH_HOME 定下来再解析 profile，
    // 否则 profile_dir() 会读到官方 ~/.dsh，等于又用上别人的账号和工作区。
    let home = resolve_home(&settings)?;
    match &home {
        Some(h) => std::env::set_var("DSH_HOME", h),
        None => {
            // 显式共享官方数据时，把可能残留的覆盖清掉
            if std::env::var("DSH_HOME").is_ok() && settings.dsh_home.trim().is_empty() {
                std::env::remove_var("DSH_HOME");
            }
        }
    }
    let dsh_root = if !settings.dsh_root.trim().is_empty() {
        let p = PathBuf::from(settings.dsh_root.trim());
        if !is_dsh_root(&p) {
            return Err(format!(
                "指定的 DSH 安装路径不可用（缺少 resources/app/dsh）：{}",
                p.display()
            ));
        }
        p
    } else {
        locate_dsh_root().ok_or_else(|| {
            "找不到 DeepSeek Harness 安装位置，请在设置里手动指定安装目录".to_string()
        })?
    };
    let entry = dsh_entry(&dsh_root);
    if !entry.exists() {
        return Err(format!("找不到 dsh 入口：{}", entry.display()));
    }
    let host_entry = dsh_root.join(DESKTOP_HOST_REL);
    let desktop = desktop_profile();
    let node = locate_node(Some(&dsh_root))
        .ok_or_else(|| "找不到可用的 node.exe（DSH 自带的或系统 PATH 上的）".to_string())?;
    std::fs::create_dir_all(log_dir).map_err(|e| e.to_string())?;

    let port = find_free_port(PORT_BASE);

    // 关键：stdout/stderr 直接重定向到日志文件，而不是走管道。
    // Windows 上 node 检测到非 tty 管道时会改缓冲行为，`dsh web:` 那行经常拿不到；
    // 重定向到文件则与手工 `node ... > file` 完全一致（已实测必出）。
    let out_f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(log_dir.join("kernel.out.log"))
        .map_err(|e| format!("打开 kernel.out.log 失败：{e}"))?;
    let err_f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(log_dir.join("kernel.err.log"))
        .map_err(|e| format!("打开 kernel.err.log 失败：{e}"))?;

    let use_desktop_host = host_entry.is_file() && desktop.is_some();

    let mut cmd = Command::new(&node);
    if use_desktop_host {
        // 与官方 electron 主进程完全一致：
        //   argv[2] = runtimeDir  —— 也就是 dsh 包所在的那个 node_modules 顶层目录
        //   argv[3] = projectDir  —— profile 目录（<dshHome>/profiles/desktop）
        //   argv[4] = primaryRuntime
        // 注意：runtimeDir 是 `.../resources/app/dsh`，它下面就有 node_modules，
        // 而 desktop-host 会再拼 `node_modules/@deepseek-ai/dsh/package.json` 作为 installAnchor，
        // 所以这里必须传 dsh 包目录的父级，而不是 dsh 包目录本身。
        let primary = dsh_root.join(BUNDLED_RUNTIME_REL);
        let profile = desktop.clone().unwrap_or_default();
        eprintln!(
            "[nexus] 派生桌面内核: node={} host={} profile={} runtime={}",
            node.display(),
            host_entry.display(),
            profile.display(),
            dsh_root.display()
        );
        // 官方 electron 主进程用的 node 参数，照抄：
        //   --expose-internals        之后 profile 里的 purge / 内省类插件需要它
        //   --max-http-header-size    桌面版把 header 上限提到 256KB
        // desktop-host 收到的 argv[2] 必须是 **runtimeDir**（= resources/app/dsh），
        // 它会自己再拼 node_modules/@deepseek-ai/dsh/package.json 当 installAnchor。
        // 传安装根（含 .exe 的那层）会让它去 <install>/node_modules 找包，直接 ENOENT。
        let runtime_dir = dsh_runtime_dir(&dsh_root);
        cmd.arg("--expose-internals")
            .arg("--max-http-header-size=262144")
            .arg(&host_entry)
            .arg(&runtime_dir)
            .arg(&profile)
            .arg(&primary)
            .current_dir(&profile);
    } else {
        eprintln!(
            "[nexus] 派生 Web 内核（未发现 desktop profile）: node={} entry={} port={port}",
            node.display(),
            entry.display()
        );
        cmd.arg(&entry)
            .arg("web")
            .arg("--no-open")
            .arg("--port")
            .arg(port.to_string());
    }
    cmd.env_remove("ELECTRON_RUN_AS_NODE")
        // desktop-host 自己会挑端口（--port 0），把想要的端口通过环境变量传下去没人认，
        // 所以不传；下面解析 URL 时以 URL 里的真实端口为准。
        .env("DSH_NEXUS_PORT_HINT", port.to_string())
        .stdout(Stdio::from(out_f))
        .stderr(Stdio::from(err_f))
        // 内核是 node.exe，默认会给自己开一个控制台（哪怕不可见，也会在
        // 任务管理器里挂着 conhost）。用 CREATE_NO_WINDOW 彻底不申请控制台。
        .creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().map_err(|e| format!("派生内核失败：{e}"))?;
    eprintln!("[nexus] 内核已派生 pid={}", child.id());

    let log_path = log_dir.join("kernel.out.log");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(KERNEL_TIMEOUT_SECS);
    let mut url = String::new();
    let mut url_port: Option<u16> = None;

    // 从日志文件里 tail 出 URL（stdout 已重定向到文件，等价于手工 `node ... > log` 的实测可靠路径）
    while std::time::Instant::now() < deadline {
        if let Ok(text) = std::fs::read_to_string(&log_path) {
            for l in text.lines() {
                if let Some(pos) = l.find("http://127.0.0.1:") {
                    let cand = l[pos..].trim().to_string();
                    if cand.contains("token=") {
                        url = cand;
                        break;
                    }
                }
            }
        }
        if !url.is_empty() {
            break;
        }

        // 子进程若已退出就没必要再等了，直接带上 stderr 报错
        if let Ok(Some(status)) = child.try_wait() {
            let err_txt = std::fs::read_to_string(log_dir.join("kernel.err.log"))
                .unwrap_or_default()
                .lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(" | ");
            return Err(format!(
                "内核进程提前退出（status={status}）{}",
                if err_txt.is_empty() { String::new() } else { format!("，stderr：{err_txt}") }
            ));
        }

        std::thread::sleep(std::time::Duration::from_millis(150));
    }

    // 兜底：端口已通但日志未出，试着从 303 Location 里取（若内核返回 401 则此路不通）
    if url.is_empty() {
        let probe_deadline =
            std::time::Instant::now() + std::time::Duration::from_secs(KERNEL_PROBE_SECS);
        // desktop-host 用 0 端口时不知道它落在哪个端口上，扫一段常见区间
        let candidates: Vec<u16> = std::iter::once(port)
            .chain(PORT_BASE..PORT_BASE + 40)
            .chain(50000u16..50120)
            .collect();
        while std::time::Instant::now() < probe_deadline {
            for &p in &candidates {
                if let Some(found) = probe_token(p) {
                    url = found;
                    url_port = Some(p);
                    eprintln!("[nexus] 通过 303 Location 拿到内核 URL（端口 {p}）");
                    break;
                }
            }
            if !url.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    }

    if url.is_empty() {
        let _ = child.kill();
        return Err(format!(
            "内核未在 {}s 内就绪（日志：{}）",
            KERNEL_TIMEOUT_SECS,
            log_path.display()
        ));
    }

    let real_port = url_port.unwrap_or_else(|| {
        url.split("127.0.0.1:")
            .nth(1)
            .and_then(|s| s.split('/').next())
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(port)
    });

    // 落盘 kernel.json：诊断用，也方便外部脚本/插件读取当前内核地址
    let info = KernelInfo { url: url.clone(), port: real_port, pid: child.id(), reused: false };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let payload = serde_json::json!({
        "url": info.url,
        "pid": info.pid,
        "port": info.port,
        "reused": info.reused,
        "startedAtUnixMs": stamp,
        "desktopHost": use_desktop_host,
    });
    if let Ok(txt) = serde_json::to_string_pretty(&payload) {
        let _ = std::fs::write(log_dir.join("kernel.json"), txt);
    }

    Ok((info, child))
}

/// 探一次根路径：401 = 还没拿到 token 路径；303/302 = Location 里带 token
fn probe_token(port: u16) -> Option<String> {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let req = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    std::io::Write::write_all(&mut s, req.as_bytes()).ok()?;
    let mut resp = String::new();
    let _ = std::io::Read::read_to_string(&mut s, &mut resp);
    let loc = resp
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("location:"))?;
    let v = loc[9..].trim();
    if !v.contains("token=") {
        return None;
    }
    Some(if v.starts_with("http") {
        v.to_string()
    } else {
        format!("http://127.0.0.1:{port}{v}")
    })
}

/// 收掉内核整棵进程树（node 会 fork 子进程，kill 单 pid 会留孤儿）
fn reap(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

// ── Tauri 命令 ──────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
struct Versions {
    rust: String,
    tauri: String,
    webview: String,
}

#[derive(Debug, Serialize)]
struct EnvPayload {
    root: String,
    #[serde(rename = "titlebarHeight")]
    titlebar_height: u32,
    settings: SkinSettings,
    kernel: KernelInfo,
    versions: Versions,
    /// 免安装版首启向导用的安装位置 / 数据目录状态
    setup: SetupStatus,
}

#[tauri::command]
fn nexus_env(state: State<'_, AppState>) -> EnvPayload {
    let settings = state.settings.lock().map(|g| g.clone()).unwrap_or_default();
    let kernel = state.kernel.lock().map(|g| g.info.clone()).unwrap_or_default();
    EnvPayload {
        root: state.root.display().to_string(),
        titlebar_height: TITLEBAR_H,
        settings,
        kernel,
        versions: Versions {
            rust: option_env!("CARGO_PKG_VERSION").unwrap_or("0.1.0").to_string(),
            tauri: "2".into(),
            webview: "WebView2".into(),
        },
        setup: setup_status(state),
    }
}

/// 免安装版首启向导的数据：当前探测到的安装位置、home 位置、是否已初始化
#[derive(Debug, Serialize)]
struct SetupStatus {
    /// 探测到的 DSH 安装根（用户没手动指定时的猜测值）
    detected_root: String,
    /// 是否真的可用
    root_ok: bool,
    /// 生效中的 DSH_HOME
    home: String,
    /// 是否走独立 home
    isolated: bool,
    /// 独立 home 里是否已经有 profile（决定要不要显示「首次初始化」）
    seeded: bool,
    /// 独立 home 里是否已有账号记录
    has_credentials: bool,
}

/// 用户在「用户须知」页点了同意。
///
/// 写入 `<data>/consent.json` 后置位 `CONSENT_OK`，启动等待线程据此放行。
/// `engine` 传了就顺手写进设置 —— 启动页顺便让用户挑渲染内核，省一次进设置。
#[tauri::command]
fn nexus_consent(
    state: State<'_, AppState>,
    accepted: bool,
    engine: Option<String>,
) -> Result<bool, String> {
    if let Some(e) = engine.as_deref() {
        let e = e.trim();
        if e == "chromium" || e == "webview2" {
            if let Ok(mut s) = state.settings.lock() {
                s.engine = e.to_string();
                let snapshot = s.clone();
                drop(s);
                write_settings(&state.data, &snapshot);
            }
        }
    }
    if !accepted {
        return Ok(false);
    }
    write_consent(&state.data).map_err(|e| format!("写入同意记录失败：{e}"))?;
    CONSENT_OK.store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(true)
}

#[tauri::command]
fn setup_status(state: State<'_, AppState>) -> SetupStatus {    let s = state.settings.lock().map(|g| g.clone()).unwrap_or_default();
    let detected = if !s.dsh_root.trim().is_empty() {
        PathBuf::from(s.dsh_root.trim())
    } else {
        locate_dsh_root().unwrap_or_default()
    };
    let home = if s.isolated_home {
        if s.dsh_home.trim().is_empty() {
            nexus_home_default()
        } else {
            PathBuf::from(s.dsh_home.trim())
        }
    } else {
        home_root()
    };
    SetupStatus {
        root_ok: !detected.as_os_str().is_empty() && is_dsh_root(&detected),
        detected_root: detected.display().to_string(),
        seeded: home.join("profiles").join("desktop").join("package.json").is_file(),
        has_credentials: home.join(".credentials.yaml").is_file(),
        home: home.display().to_string(),
        isolated: s.isolated_home,
    }
}

/// 校验用户手选的安装目录：接受安装根，也接受直接选到 resources/app/dsh
#[tauri::command]
fn validate_dsh_root(path: String) -> Result<String, String> {    let p = PathBuf::from(path.trim());
    if is_dsh_root(&p) {
        return Ok(p.display().to_string());
    }
    // 用户可能选到了 resources 或 resources/app 这一层，往上找一找
    let mut cur = p.clone();
    for _ in 0..4 {
        if is_dsh_root(&cur) {
            return Ok(cur.display().to_string());
        }
        match cur.parent() {
            Some(parent) => cur = parent.to_path_buf(),
            None => break,
        }
    }
    Err(format!(
        "这个目录里没有 DeepSeek Harness（缺少 resources/app/dsh）：{}",
        p.display()
    ))
}

// ── 免安装版：目录选择 / 桌面快捷方式 / 数据目录搬家 ────────────────────────

/// 弹系统「选择文件夹」对话框。用户取消返回 None。
///
/// `kind` 决定起始目录：`dsh` 猜 DSH 安装位置，`home` 猜数据目录，
/// `any` 就从文档目录开始。
#[tauri::command]
async fn pick_folder(
    app: tauri::AppHandle,
    kind: Option<String>,
    title: Option<String>,
) -> Result<Option<String>, String> {
    let kind = kind.unwrap_or_else(|| "any".into());
    let start: PathBuf = match kind.as_str() {
        "dsh" => locate_dsh_root()
            .or_else(|| dsh_root_candidates().into_iter().find(|p| p.is_dir()))
            .unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())),
        "home" => nexus_home_default()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())),
        _ => PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Documents"),
    };
    let dialog_title = title.unwrap_or_else(|| "选择目录".into());

    let app2 = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || app2.dialog().file().set_title(&dialog_title).set_directory(&start).blocking_pick_folder())
        .await
        .map_err(|e| format!("对话框线程异常：{e}"))?;

    Ok(picked.and_then(|p| match p {
        FilePath::Path(pb) => Some(pb.display().to_string()),
        FilePath::Url(u) => u.to_file_path().ok().map(|pb| pb.display().to_string()),
    }))
}

/// 在桌面建一个指向当前 exe 的快捷方式。
///
/// 刻意不走 tauri-plugin-opener / shell：它只能打开已有文件，
/// 建 .lnk 必须自己调 IShellLink。返回落地路径供 UI 回显。
#[cfg(windows)]
fn create_lnk(lnk: &Path) -> Result<(), String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    let exe = std::env::current_exe().map_err(|e| format!("取 exe 路径失败：{e}"))?;
    let dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let icon = dir.join("resources").join("icon.ico");

    unsafe {
        // 调用线程可能已经在别的公寓里（Tauri 主线程），失败不致命
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let need_uninit = hr.is_ok();
        let result = (|| -> Result<(), String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("创建 ShellLink 失败：{e}"))?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))
                .map_err(|e| e.to_string())?;
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))
                .map_err(|e| e.to_string())?;
            link.SetDescription(&HSTRING::from("DSH Nexus"))
                .map_err(|e| e.to_string())?;
            if icon.is_file() {
                let _ = link.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0);
            }
            let pf: IPersistFile = link.cast().map_err(|e| e.to_string())?;
            pf.Save(&HSTRING::from(lnk.as_os_str()), true)
                .map_err(|e| format!("写入 .lnk 失败：{e}"))
        })();
        if need_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
fn create_lnk(_lnk: &Path) -> Result<(), String> {
    Err("仅支持 Windows".into())
}

#[tauri::command]
fn create_desktop_shortcut(state: State<'_, AppState>) -> Result<String, String> {
    let desktop = std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .map(|p| p.join("Desktop"))
        .map_err(|e| format!("取桌面路径失败：{e}"))?;
    let lnk = desktop.join("DSH Nexus.lnk");
    create_lnk(&lnk)?;

    if let Ok(mut s) = state.settings.lock() {
        s.shortcut_done = true;
        let snap = s.clone();
        drop(s);
        write_settings(&state.data, &snap);
    }
    Ok(lnk.display().to_string())
}

#[derive(Debug, Serialize)]
struct HomeInspect {
    /// 生效中的数据目录
    home: String,
    /// 是否走独立目录（false = 直接共用官方 ~/.dsh）
    isolated: bool,
    /// 目录里已经用掉多少字节（估算，跳过 node_modules 里的硬链重复计数）
    bytes: u64,
    /// 有没有会话/工作区之类的真实数据
    has_data: bool,
    /// 是否存在官方 `~/.dsh`
    official: Option<String>,
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => total += dir_size(&p),
            Ok(m) => total += m.len(),
            Err(_) => {}
        }
    }
    total
}

fn effective_home(settings: &SkinSettings) -> PathBuf {
    if !settings.isolated_home {
        return home_root();
    }
    if settings.dsh_home.trim().is_empty() {
        nexus_home_default()
    } else {
        PathBuf::from(settings.dsh_home.trim())
    }
}

#[tauri::command]
fn home_inspect(state: State<'_, AppState>) -> HomeInspect {
    let s = state.settings.lock().map(|g| g.clone()).unwrap_or_default();
    let home = effective_home(&s);
    let profile = home.join("profiles").join("desktop");
    let userdata = home.join("data");
    let has_data = profile.join("data").is_dir()
        || userdata.is_dir()
        || home.join("sessions").is_dir();
    let official = {
        let p = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".dsh");
        p.is_dir().then(|| p.display().to_string())
    };
    HomeInspect {
        bytes: dir_size(&home),
        home: home.display().to_string(),
        isolated: s.isolated_home,
        has_data,
        official,
    }
}

/// 把当前数据目录搬到 `target`。
///
/// 只搬 `profiles/`：插件实体用 NTFS 硬链接（同卷零拷贝，跨卷自动真复制），
/// 用户数据（会话/设置）真拷贝。搬完写 `dsh_home`，下次启动即在新区。
#[tauri::command]
fn home_migrate(state: State<'_, AppState>, target: String) -> Result<String, String> {
    let target = target.trim();
    if target.is_empty() {
        return Err("目标目录不能为空".into());
    }
    let s = state.settings.lock().map(|g| g.clone()).unwrap_or_default();
    let from = effective_home(&s);
    let to = PathBuf::from(target);
    if from == to {
        return Err("目标目录和当前目录相同".into());
    }
    std::fs::create_dir_all(&to).map_err(|e| format!("创建目标目录失败：{e}"))?;

    let src_profile = from.join("profiles").join("desktop");
    let dst_profile = to.join("profiles").join("desktop");
    if src_profile.is_dir() {
        std::fs::create_dir_all(&dst_profile).map_err(|e| format!("建 profile 目录失败：{e}"))?;
        let mut linked = 0usize;
        let mut copied = 0usize;
        for name in ["package.json", "cordis.yml", "cordis.patch.yml", "pnpm-workspace.yaml"] {
            let f = src_profile.join(name);
            if f.is_file() {
                let _ = std::fs::copy(&f, dst_profile.join(name));
            }
        }
        let nm = src_profile.join("node_modules");
        if nm.is_dir() {
            let mut stack = vec![nm.clone()];
            while let Some(dir) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for entry in rd.flatten() {
                    let p = entry.path();
                    let Ok(m) = std::fs::symlink_metadata(&p) else {
                        continue;
                    };
                    let rel = p.strip_prefix(&src_profile).unwrap_or(&p);
                    let dst = dst_profile.join(rel);
                    if m.is_dir() {
                        let _ = std::fs::create_dir_all(&dst);
                        stack.push(p);
                    } else if m.is_file() {
                        // 同卷先试硬链（0 字节、0 耗时）；跨卷或已存在就退回复制
                        if std::fs::hard_link(&p, &dst).is_ok() {
                            linked += 1;
                        } else if std::fs::copy(&p, &dst).is_ok() {
                            copied += 1;
                        }
                    }
                }
            }
        }
        // 用户真实数据：真拷贝（搬家后两边都还能回滚）
        for name in ["data", "sessions", "history", "workspaces"] {
            let f = src_profile.join(name);
            if f.is_dir() {
                let _ = copy_dir(&f, &dst_profile.join(name));
            }
        }
        eprintln!("[nexus] 数据目录搬家：硬链 {linked} 个、复制 {copied} 个文件");
    }

    if let Ok(mut g) = state.settings.lock() {
        g.isolated_home = true;
        g.dsh_home = to.display().to_string();
        let snap = g.clone();
        drop(g);
        write_settings(&state.data, &snap);
    }
    Ok(to.display().to_string())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        let p = entry.path();
        let dst = to.join(entry.file_name());
        if p.is_dir() {
            copy_dir(&p, &dst)?;
        } else if p.is_file() {
            std::fs::copy(&p, &dst)?;
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct SkinPatch {
    skin: Option<String>,
    density: Option<String>,
    radius: Option<f64>,
    font_scale: Option<f64>,
    font: Option<String>,
    glow: Option<f64>,
    motion: Option<String>,
    material: Option<String>,
    #[serde(rename = "showStatusBar")]
    show_status_bar: Option<bool>,
    #[serde(rename = "isolatedHome")]
    isolated_home: Option<bool>,
    #[serde(rename = "dshHome")]
    dsh_home: Option<String>,
    #[serde(rename = "shortcutDone")]
    shortcut_done: Option<bool>,
    #[serde(rename = "dshRoot")]
    dsh_root: Option<String>,
    engine: Option<String>,
    #[serde(rename = "chromiumPath")]
    chromium_path: Option<String>,
    #[serde(rename = "chromiumProfile")]
    chromium_profile: Option<String>,
}

#[tauri::command]
fn apply_settings(patch: SkinPatch, app: tauri::AppHandle) -> SkinSettings {
    let state: State<AppState> = app.state();
    let next = {
        let mut s = state.settings.lock().unwrap();
        if let Some(v) = patch.skin { s.skin = v; }
        if let Some(v) = patch.density { s.density = v; }
        if let Some(v) = patch.radius { s.radius = v; }
        if let Some(v) = patch.font_scale { s.font_scale = v; }
        if let Some(v) = patch.font { s.font = v; }
        if let Some(v) = patch.glow { s.glow = v; }
        if let Some(v) = patch.motion { s.motion = v; }
        if let Some(v) = patch.material { s.material = v; }
        if let Some(v) = patch.show_status_bar { s.show_status_bar = v; }
        if let Some(v) = patch.isolated_home { s.isolated_home = v; }
        if let Some(v) = patch.dsh_home { s.dsh_home = v; }
        if let Some(v) = patch.shortcut_done { s.shortcut_done = v; }
        if let Some(v) = patch.dsh_root { s.dsh_root = v; }
        if let Some(v) = patch.engine { s.engine = v; }
        if let Some(v) = patch.chromium_path { s.chromium_path = v; }
        if let Some(v) = patch.chromium_profile { s.chromium_profile = v; }
        s.clone()
    };
    write_settings(&state.data, &next);
    let _ = app.emit("nexus://settings", next.clone());
    next
}

/// 读外壳 ui/ 目录下的样式文件。
///
/// 为什么由外壳给而不是插件给：插件可以被用户在「插件」页关掉，
/// 皮肤/液态玻璃/壁纸属于外观基线，不能随插件开关抖动。
#[tauri::command]
fn skin_css(state: State<'_, AppState>, file: Option<String>) -> String {
    let rel = file.unwrap_or_else(|| "skin.css".to_string());
    // 只允许 ui/ 目录下的 .css，挡住 .. 和绝对路径
    let ok = rel.ends_with(".css")
        && !rel.contains("..")
        && !rel.contains('/')
        && !rel.contains('\\');
    if !ok {
        return String::new();
    }
    std::fs::read_to_string(state.ui.join(rel)).unwrap_or_default()
}

/// 极简 base64（不引依赖，壁纸只是内网数据，够用）
fn base64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// 列出可用壁纸文件名（给设置面板做选择列表）
#[tauri::command]
fn wallpaper_url(state: State<'_, AppState>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // 1) 外壳 ui/ 与 ui/wallpapers/ 里自带的壁纸
    for name in ["wallpaper.jpg", "wallpaper.png", "wallpaper.webp"] {
        if state.ui.join(name).is_file() {
            out.push(name.to_string());
        }
    }
    for dir in wallpaper_dirs(&state) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut extra: Vec<String> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let p = e.path();
                let ext = p.extension()?.to_str()?.to_ascii_lowercase();
                if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "avif") {
                    let n = p.file_name()?.to_string_lossy().to_string();
                    // 去重（ui/ 与 ui/wallpapers/ 可能有同名）
                    if out.iter().any(|x| x == &n) {
                        None
                    } else {
                        Some(n)
                    }
                } else {
                    None
                }
            })
            .collect();
        extra.sort();
        out.extend(extra);
    }
    out
}

/// 壁纸搜索目录：外壳自带 → 用户目录（%LOCALAPPDATA%\DSH Nexus\wallpapers）。
///
/// 用户目录是给"我自己换张图"留的口子：不用改安装目录，把图片丢进去
/// 就能在设置里选到，重装/升级也不会被覆盖。
fn wallpaper_dirs(state: &AppState) -> Vec<PathBuf> {
    let mut dirs = vec![state.ui.join("wallpapers")];
    // 不引 dirs crate（外壳依赖已经够少）：LOCALAPPDATA 在 Windows 上必然存在
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        if !base.trim().is_empty() {
            dirs.push(PathBuf::from(base).join("DSH Nexus").join("wallpapers"));
        }
    }
    dirs
}

/// 把壁纸读成 data URL。
#[tauri::command]
fn wallpaper_data(state: State<'_, AppState>, name: Option<String>) -> String {
    let name = name.unwrap_or_else(|| "wallpaper.jpg".to_string());
    // 只允许纯文件名，禁止任何路径分隔符
    let ok = !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && ["jpg", "jpeg", "png", "webp", "avif"]
            .iter()
            .any(|e| name.to_ascii_lowercase().ends_with(&format!(".{e}")));
    if !ok {
        return String::new();
    }
    let mut candidates = vec![state.ui.join(&name)];
    for dir in wallpaper_dirs(&state) {
        candidates.push(dir.join(&name));
    }
    let Some(target) = candidates.into_iter().find(|p| p.is_file()) else {
        return String::new();
    };
    let bytes = match std::fs::read(&target) {
        Ok(b) => b,
        Err(_) => return String::new(),
    };
    // 壁纸太大没必要，超过 24MB 直接放弃
    if bytes.len() > 24 * 1024 * 1024 {
        return String::new();
    }
    let mime = match target
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        _ => "image/jpeg",
    };
    format!("data:{mime};base64,{}", base64_encode(&bytes))
}

/// 打开壁纸目录（资源管理器），方便用户自己丢图进去。
#[tauri::command]
fn open_wallpaper_dir(state: State<'_, AppState>) -> String {
    let dir = wallpaper_dirs(&state)
        .into_iter()
        .nth(1)
        .unwrap_or_else(|| state.ui.join("wallpapers"));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(&path).spawn();
    }
    path
}

/// 探活：带 token 的 URL 返回 303（换 cookie）= 就绪且已认证
#[tauri::command]
async fn kernel_health(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let url = state.kernel.lock().map(|g| g.info.url.clone()).unwrap_or_default();
    if url.is_empty() {
        return Ok(serde_json::json!({ "ok": false }));
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .map_err(|e| e.to_string())?;
    match client.get(&url).send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let ok = matches!(status, 200 | 302 | 303);
            Ok(serde_json::json!({
                "ok": ok,
                "status": status,
                "authenticated": matches!(status, 302 | 303),
            }))
        }
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.to_string() })),
    }
}

#[tauri::command]
fn restart_kernel(app: tauri::AppHandle) -> Result<String, String> {
    let state: State<AppState> = app.state();
    {
        let mut k = state.kernel.lock().unwrap();
        if let Some(mut child) = k.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if k.info.pid != 0 {
            reap(k.info.pid);
        }
        k.info = KernelInfo::default();
    }
    let (info, child) = spawn_kernel(&state.root.join("logs"))?;
    let url = info.url.clone();
    {
        let mut k = state.kernel.lock().unwrap();
        k.info = info;
        k.child = Some(child);
    }
    Ok(url)
}

#[tauri::command]
fn window_control(window: tauri::Window, action: String) -> Result<(), String> {
    match action.as_str() {
        "minimize" => window.minimize().map_err(|e| e.to_string()),
        // 无边框窗口下 is_maximized 偶发误报，所以额外记录一次自己的状态，
        // 两者都认为「没最大化」才走 maximize。
        "maximize" => {
            let wm = window.is_maximized().unwrap_or(false);
            if wm {
                window.unmaximize().map_err(|e| e.to_string())
            } else {
                window.maximize().map_err(|e| e.to_string())
            }
        }
        "close" => window.close().map_err(|e| e.to_string()),
        "fullscreen" => {
            let fs = window.is_fullscreen().unwrap_or(false);
            window.set_fullscreen(!fs).map_err(|e| e.to_string())
        }
        other => Err(format!("unknown window action: {other}")),
    }
}

/// 窗口材质切换（仅 Windows）。
///
/// - `mica`     Win11 的 Mica —— 取桌面壁纸低频色，随壁纸变化，最省电
/// - `acrylic`  Win11 的 Acrylic 亚克力 —— 实时模糊背后内容
/// - `liquid`   液态玻璃 —— 先用 Acrylic 打底拿到真·实时模糊，
///              再由前端的 `html[data-nx-material='liquid']` 叠折射高光/边缘光/噪点
/// - `none`     完全不透明
///
/// 注意：Mica/Acrylic 都要求窗口透明（`transparent(true)`），且 Win10 1809 以下不支持；
/// 失败时只打日志、不抛错，前端退回纯 CSS 玻璃，不能让材质问题把窗口搞没。
#[tauri::command]
fn set_material(window: tauri::Window, material: String) -> Result<String, String> {
    #[cfg(windows)]
    {
        use window_vibrancy::{apply_acrylic, apply_mica, clear_acrylic, clear_mica};
        let applied = match material.as_str() {
            "mica" => {
                let _ = clear_acrylic(&window);
                apply_mica(&window, None).is_ok()
            }
            // 液态玻璃要「看得见的实时模糊」，Acrylic 比 Mica 更合适
            "liquid" | "acrylic" => {
                let _ = clear_mica(&window);
                // 参数是 RGB 着色（最后一位是不透明度 0~255），这里给极淡的冷色底
                apply_acrylic(&window, Some((12, 14, 22, 120))).is_ok()
            }
            _ => {
                let _ = clear_mica(&window);
                let _ = clear_acrylic(&window);
                false
            }
        };
        Ok(format!("{material}:{}", if applied { "native" } else { "css" }))
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Ok(format!("{material}:css"))
    }
}

#[tauri::command]
fn toggle_devtools(window: tauri::Window) -> Result<(), String> {
    #[cfg(debug_assertions)]
    {
        window.open_devtools();
        Ok(())
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = &window;
        Err("devtools only in debug build".into())
    }
}

#[tauri::command]
fn open_external(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("only http(s) allowed".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn kill_kernel(state: State<'_, AppState>) -> bool {
    let mut k = state.kernel.lock().unwrap();
    let pid = k.info.pid;
    if let Some(mut child) = k.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if pid != 0 {
        reap(pid);
        return true;
    }
    false
}

/// 无边框窗口的真拖拽：必须由 Rust 调 `start_dragging`，
/// CSS 的 `-webkit-app-region: drag` 在 Tauri/WebView2 下无效。
#[tauri::command]
fn start_drag_window(window: tauri::Window) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
struct PluginEntry {
    name: String,
    version: String,
    kind: String,
    path: String,
    enabled: bool,
}

#[derive(Debug, Serialize)]
struct PluginList {
    items: Vec<PluginEntry>,
    roots: Vec<String>,
}

/// 枚举已安装插件：扫 dsh 的 node_modules/@deepseek-ai/ 下所有带 dsh 字段的包，
/// 再加上用户 profile 里装的扩展（~/.dsh/profiles/*/package.json 的 dependencies）。
#[tauri::command]
fn list_plugins(state: State<'_, AppState>) -> PluginList {
    let mut items: Vec<PluginEntry> = Vec::new();
    let mut roots: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    let mut scan_dir = |dir: &Path, kind: &str, items: &mut Vec<PluginEntry>| {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for ent in rd.flatten() {
            let path = ent.path();
            let pkg = path.join("package.json");
            let Ok(raw) = std::fs::read_to_string(&pkg) else { continue };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or_default().to_string();
            if name.is_empty() || !seen.insert(name.clone()) {
                continue;
            }
            // 只要 dsh 相关包：有 dsh 字段，或包名带 dsh/cordis
            let has_dsh = v.get("dsh").is_some();
            if !has_dsh && !name.contains("dsh") && !name.contains("cordis") {
                continue;
            }
            items.push(PluginEntry {
                version: v.get("version").and_then(|x| x.as_str()).unwrap_or("-").to_string(),
                kind: kind.to_string(),
                path: path.display().to_string(),
                enabled: true,
                name,
            });
        }
    };

    // 1) 内核自带插件
    if let Some(dsh_root) = locate_dsh_root() {
        let bundled = dsh_root.join("node_modules").join("@deepseek-ai");
        roots.push(bundled.display().to_string());
        scan_dir(&bundled, "builtin", &mut items);
    }

    // 2) 用户 profile 里装的扩展
    if let Ok(home) = std::env::var("USERPROFILE") {
        let profiles = PathBuf::from(home).join(".dsh").join("profiles");
        if let Ok(rd) = std::fs::read_dir(&profiles) {
            for ent in rd.flatten() {
                let nm = ent.path().join("node_modules").join("@deepseek-ai");
                if nm.is_dir() {
                    roots.push(nm.display().to_string());
                    scan_dir(&nm, "user", &mut items);
                }
            }
        }
    }

    // 3) 项目侧插件目录（如果用户想放自定义插件）
    let local = state.root.join("plugins");
    if local.is_dir() {
        roots.push(local.display().to_string());
        scan_dir(&local, "local", &mut items);
    }

    items.sort_by(|a, b| a.name.cmp(&b.name));
    PluginList { items, roots }
}

/// 读取插件包的 dsh 清单片段（给插件面板显示 "它到底做什么"）
#[tauri::command]
fn read_plugin_source(path: String) -> Result<serde_json::Value, String> {
    let pkg = Path::new(&path).join("package.json");
    let raw = std::fs::read_to_string(&pkg).map_err(|e| format!("读取 {} 失败: {e}", pkg.display()))?;
    let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let dsh = v.get("dsh").cloned().unwrap_or(serde_json::Value::Null);
    Ok(serde_json::json!({
        "name": v.get("name").cloned().unwrap_or_default(),
        "version": v.get("version").cloned().unwrap_or_default(),
        "description": v.get("description").cloned().unwrap_or_default(),
        "main": v.get("main").cloned().unwrap_or_default(),
        "dsh": dsh,
    }))
}

/// 把 dsh 自带插件目录复制一份到 Nexus 自己的 plugins/ 下。
///
/// 只是「复制副本」，不改动用户安装目录，也不参与内核加载——
/// 目的是让本地可以改样式/源码而不污染原安装。
#[tauri::command]
fn install_plugin_copy(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let src = PathBuf::from(&path);
    if !src.is_dir() {
        return Err(format!("不是目录: {}", src.display()));
    }
    let name = src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无法取得插件名".to_string())?
        .to_string();

    let dest_root = state.root.join("plugins");
    std::fs::create_dir_all(&dest_root).map_err(|e| e.to_string())?;
    let dest = dest_root.join(&name);
    if dest.exists() {
        return Ok(format!("已存在副本：{}", dest.display()));
    }

    copy_tree(&src, &dest)?;
    Ok(dest.display().to_string())
}

fn copy_tree(src: &Path, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let rd = std::fs::read_dir(src).map_err(|e| e.to_string())?;
    for ent in rd.flatten() {
        let from = ent.path();
        let to = dest.join(ent.file_name());
        let meta = ent.metadata().map_err(|e| e.to_string())?;
        if meta.is_dir() {
            // 跳过 node_modules 与 .git，避免复制成百上千的依赖
            let nm = ent.file_name();
            let nm = nm.to_string_lossy();
            if nm == "node_modules" || nm == ".git" {
                continue;
            }
            copy_tree(&from, &to)?;
        } else if meta.is_file() {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ── 启动 ────────────────────────────────────────────────────────────────────

/// 自建协议 nexusasset:// 提供 ui/ 目录下的静态资源。
///
/// 为什么需要：宿主页面带着 `style-src 'self' 'unsafe-inline'` 一类约束，
/// `<link href="file:///...">` 会被拒、`<style>` 内联又受 CSP 限制；
/// 用自建 origin 提供服务后，在页面里直接 <link> 即可，样式完整生效。
/// 把外壳 UI 目录挂到内核的 HTTP 服务上（`http://127.0.0.1:<port>/nexus-ui/...`）。
///
/// WebView2 模式没有这个需求 —— 它走 `nexusasset://` 自定义协议；
/// **Chromium 模式必须走这条路**，因为 Chromium 不认自定义协议，
/// 而 inject.js 只能从页面同源拉取，否则跨域 404。
///
/// 只用最小的 HTTP/1.1 实现（一次性短连接），所以不用引 hyper/axum。
#[cfg(any())]
fn _unused() {}

pub fn spawn_ui_server(ui_dir: PathBuf, kernel_url: String) -> Option<u16> {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    let _ = &kernel_url;
    // Arc 里存**规范化之后的**根目录：Windows 下 canonicalize 会加上 \\?\ 前缀，
    // 而 root.join(rel) 在 root 未规范化时拿不到那个前缀，starts_with 必然 false。
    let root = Arc::new(ui_dir.canonicalize().unwrap_or(ui_dir));
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let root = root.clone();
            std::thread::spawn(move || {
                // 注意：这里不能写 move 里的 `root` —— 外层已经 Arc 克隆过了，
                // 内层直接借用即可（Arc<PathBuf> 解引用到 PathBuf）。
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(3)));
                let mut buf = [0u8; 4096];
                let Ok(n) = s.read(&mut buf) else { return };
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/")
                    .to_string();

                let rel = path
                    .trim_start_matches("/nexus-ui/")
                    .trim_start_matches("/nexus-ui")
                    .trim_start_matches('/');

                // 窗口控制回调：Chromium 模式下页面调不到 Tauri IPC，
                // 只能通过这个 HTTP 端点通知宿主窗口执行 minimize/maximize/close。
                if rel.starts_with("__nexus/win") {
                    let action = req
                        .split("action=")
                        .nth(1)
                        .map(|s| s.split(['&', ' ', '\r', '\n']).next().unwrap_or("").to_string())
                        .unwrap_or_default();
                    crate::chromium_host::request_window_action(&action);
                    let body = b"ok";
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes());
                    let _ = s.write_all(body);
                    return;
                }

                let rel = if rel.is_empty() { "skin.css" } else { rel };
                let target = root.join(rel);
                let ok = target
                    .canonicalize()
                    .map(|p| p.starts_with(root.as_path()))
                    .unwrap_or(false);

                if !ok {
                    eprintln!(
                        "[nexus] ui-server 404 path={path} rel={rel} target={}",
                        target.display()
                    );
                    let _ = s.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                let Ok(body) = std::fs::read(&target) else {
                    let _ = s.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                };
                let mime = match target.extension().and_then(|e| e.to_str()).unwrap_or("") {
                    "css" => "text/css; charset=utf-8",
                    "js" | "mjs" => "text/javascript; charset=utf-8",
                    "html" => "text/html; charset=utf-8",
                    "json" => "application/json; charset=utf-8",
                    "svg" => "image/svg+xml",
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "webp" => "image/webp",
                    "avif" => "image/avif",
                    "ico" => "image/x-icon",
                    _ => "application/octet-stream",
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
                let _ = s.flush();
            });
        }
    });

    Some(port)
}

fn serve_ui(root: PathBuf, request: tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::{Response, StatusCode};

    let path = request.uri().path().trim_start_matches('/');
    let rel = if path.is_empty() { "skin.css" } else { path };
    let target = root.join(rel);

    // 目录穿越保护
    let ok = target
        .canonicalize()
        .map(|p| p.starts_with(&root))
        .unwrap_or(false);

    if !ok {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header("Access-Control-Allow-Origin", "*")
            .body(Vec::new())
            .unwrap();
    }

    let mime = match target.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };

    match std::fs::read(&target) {
        Ok(body) => Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", mime)
            .header("Access-Control-Allow-Origin", "*")
            .header("Cache-Control", "no-store")
            .body(body)
            .unwrap(),
        Err(_) => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header("Access-Control-Allow-Origin", "*")
            .body(Vec::new())
            .unwrap(),
    }
}

/// 应用图标。
///
/// 三级 fallback，任何一级成功都能让任务栏显示 Nexus 的 N：
///   1. exe 内嵌 GROUP_ICON 32512 —— 按 SM_CXICON（任务栏实际尺寸）挑帧，
///      Windows 可能存的是 PNG 压缩帧，所以必须有 `image-png`。
///   2. exe 内嵌 ICON 资源里逐个尺寸试（32 → 48 → 64 → 256）。
///   3. 开发时磁盘上的 `icons/icon.png`（仅当 exe 未嵌资源）。
///
/// 之前任务栏是空白，就是因为 tauri 默认没开 `image-ico` / `image-png`，
/// `LoadImageW` 走到解码分支直接失败、`Err` 被 `app_icon()` 吞掉。
fn app_icon() -> Option<tauri::image::Image<'static>> {
    use tauri::image::Image;

    // ——— 1. 标准路径：tauri-build 写入的 GROUP_ICON(32512) ———
    match tauri::image::default_window_icon_from_app_icon_resource() {
        Some(icon) => {
            eprintln!(
                "[nexus] 窗口图标：GROUP_ICON 32512 载入成功 {}x{}",
                icon.width(),
                icon.height()
            );
            return Some(icon);
        }
        None => {
            eprintln!("[nexus] 窗口图标：GROUP_ICON 32512 载入失败，尝试逐尺寸 ICON 资源");
        }
    }

    // ——— 2. 逐尺寸试 ICON 资源（ico 里各帧的 ID 依次是 1,2,3,4…） ———
    for size in [32u32, 48, 64, 128, 256] {
        for id in 1u16..=8u16 {
            if let Ok(icon) = Image::from_icon_resource(id, size, size) {
                eprintln!("[nexus] 窗口图标：ICON id={id} @ {size}px 载入成功");
                return Some(icon);
            }
        }
    }
    eprintln!("[nexus] 窗口图标：内置资源全部载入失败，回退磁盘 icon.png");

    // ——— 3. 磁盘回退（只对开发目录有效，免安装包走的是 1/2） ———
    let dev_png = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("icons")
        .join("icon.png");
    match Image::from_path(&dev_png) {
        Ok(icon) => {
            eprintln!("[nexus] 窗口图标：磁盘 icon.png 载入成功 {}x{}", icon.width(), icon.height());
            Some(icon)
        }
        Err(e) => {
            eprintln!("[nexus] 窗口图标：全部失败，任务栏将没有图标（{e}）");
            None
        }
    }
}

/// Chromium 内核启动路径。
///
/// 流程：
///   1. 拉 dsh 内核（与 WebView2 路线完全一样，只是渲染端不同）
///   2. 找 Chromium 可执行文件并拉起，带 `--app=<内核URL>` + `--remote-debugging-port`
///   3. 建 Win32 宿主窗口，把 Chromium 的 `Chrome_WidgetWin_1` SetParent 进去
///   4. 宿主窗口消息循环跑在当前线程
///
/// 这一步会**阻塞**到窗口关闭，所以必须在独立线程里跑。
fn start_chromium_engine(app: tauri::AppHandle, settings: SkinSettings) -> Result<(), Box<dyn std::error::Error>> {
    // 内核
    let state: State<AppState> = app.state();
    let (kernel_info, kernel_child) = spawn_kernel(&state.root.join("logs"))?;
    let boot_url = kernel_info.url.clone();
    eprintln!("[nexus] chromium 模式：内核已就绪 {boot_url}");
    {
        let mut k = state.kernel.lock().unwrap();
        k.info = kernel_info.clone();
        k.child = Some(kernel_child);
    }

    // Chromium
    let app_root = state.root.clone();
    let chromium_exe = if settings.chromium_path.trim().is_empty() {
        chromium::locate_chromium(&app_root)
            .ok_or("找不到 Chromium：请在「设置 → 外观 → 渲染内核」里指定 chrome.exe 路径")?
    } else {
        PathBuf::from(&settings.chromium_path)
    };

    let profile_dir = if settings.chromium_profile.trim().is_empty() {
        default_chromium_profile()
    } else {
        PathBuf::from(&settings.chromium_profile)
    };

    eprintln!(
        "[nexus] chromium 模式：exe={} profile={}",
        chromium_exe.display(),
        profile_dir.display()
    );

    // 窗口尺寸就用主屏工作区，别写死 1360×880
    let (win_w, win_h) = primary_workarea();
    let mut cfg = chromium::ChromiumConfig::new(&chromium_exe, &profile_dir, &boot_url);
    cfg.width = win_w as u32;
    cfg.height = win_h as u32;

    let mut proc_ = chromium::spawn(&cfg, &state.root.join("logs"))?;
    eprintln!(
        "[nexus] chromium 已启动 pid={} cdp_port={}",
        proc_.pid, proc_.port
    );
    // spawn 内部已阻塞到 DevToolsActivePort 出现并取到 ws_browser；
    // 下面这条日志若出现，说明 spawn 成功返回了。
    eprintln!("[nexus] chromium spawn 返回：ws={}", proc_.ws_browser);

    // 等 Chromium 把窗口建出来
    //
    // 这里没法只按 pid 找：Chromium 的浏览器进程会立刻 fork 一个渲染进程，
    // Chrome_WidgetWin_1 通常挂在**主进程**上，但也可能在别的进程里（后台
    // 初始化 / 单例转交）。所以先按 pid 找，找不到再退回"全桌面找新出现的
    // Chrome_WidgetWin_1"，最后才报错。
    let chrome_hwnd = wait_for_chrome_window(proc_.pid, std::time::Duration::from_secs(30))
        .ok_or("Chromium 启动了，但 30 秒内没找到 Chrome_WidgetWin_1 窗口")?;
    eprintln!("[nexus] chromium 窗口 hwnd=0x{:X}", chrome_hwnd as usize);

    // —— 把外壳脚本注入 Chromium（皮肤 / 液态玻璃 / 壁纸 / 标题栏）——
    //
    // WebView2 那条路靠 Builder.initialization_script，Chromium 没有这个口子，
    // 唯一通用的办法是 CDP：`Page.addScriptToEvaluateOnNewDocument` 会在每次
    // 文档创建时先跑我们的脚本，等价于 WebView2 的 initialization_script。
    {
        let ui_dir = state.ui.clone();
        let ws = proc_.ws_browser.clone();
        let origin = match spawn_ui_server(ui_dir.clone(), boot_url.clone()) {
            Some(p) => {
                eprintln!("[nexus] 外壳 UI 服务：http://127.0.0.1:{p}");
                format!("http://127.0.0.1:{p}")
            }
            None => {
                eprintln!("[nexus] 外壳 UI 服务启动失败，注入会退化");
                "http://127.0.0.1:1".to_string()
            }
        };
        let script = build_boot_script(&ui_dir, &origin);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            match cdp::Cdp::connect(&ws) {
                Ok(cdp) => match cdp::attach_page(&cdp, "127.0.0.1") {
                    Ok(session) => {
                        let _ = cdp.call_session("Page.enable", serde_json::json!({}), Some(&session));
                        let _ = cdp.call_session("Runtime.enable", serde_json::json!({}), Some(&session));
                        // 关键：addScriptToEvaluateOnNewDocument 只对**之后**的文档生效。
                        // 这条命令必须在 attach 完立刻发，不能等 —— 否则新文档已经跑了。
                        let _ = cdp.call_session(
                            "Page.addScriptToEvaluateOnNewDocument",
                            serde_json::json!({ "source": script }),
                            Some(&session),
                        );
                        // 当前这一屏是注入前加载的，补打一针
                        let _ = cdp.call_session(
                            "Runtime.evaluate",
                            serde_json::json!({ "expression": script, "awaitPromise": false }),
                            Some(&session),
                        );
                        eprintln!("[nexus] 外壳脚本已注入 Chromium（新文档 + 当前页）");

                        // 之后每一次 reload / 导航都重新打一针，防止页面自己跳转后
                        // new-document 脚本因为 target 换掉而丢失。
                        let script_for_watch = script.clone();
                        std::thread::spawn(move || {
                            let mut last_url = String::new();
                            loop {
                                std::thread::sleep(std::time::Duration::from_millis(1200));
                                let Ok(list) = cdp.call("Target.getTargets", serde_json::json!({}))
                                else {
                                    continue;
                                };
                                let Some(targets) =
                                    list.get("targetInfos").and_then(|x| x.as_array())
                                else {
                                    continue;
                                };
                                let url = targets
                                    .iter()
                                    .find(|t| {
                                        t.get("type").and_then(|x| x.as_str()) == Some("page")
                                    })
                                    .and_then(|t| t.get("url").and_then(|x| x.as_str()))
                                    .unwrap_or("")
                                    .to_string();
                                if url.is_empty() || url == last_url {
                                    continue;
                                }
                                last_url = url.clone();
                                if let Ok(s2) = cdp::attach_page(&cdp, "127.0.0.1") {
                                    let _ = cdp.call_session(
                                        "Page.addScriptToEvaluateOnNewDocument",
                                        serde_json::json!({ "source": script_for_watch }),
                                        Some(&s2),
                                    );
                                    let _ = cdp.call_session(
                                        "Runtime.evaluate",
                                        serde_json::json!({
                                            "expression": script_for_watch,
                                            "awaitPromise": false
                                        }),
                                        Some(&s2),
                                    );
                                    eprintln!("[nexus] 导航到 {url}，重新注入外壳");
                                }
                            }
                        });
                    }
                    Err(e) => eprintln!("[nexus] attach 页面失败：{e}"),
                },
                Err(e) => eprintln!("[nexus] 连 CDP 失败：{e}"),
            }
        });
    }

    // 建宿主窗口（会阻塞到关闭）
    let (width, height) = primary_workarea();

    let ctx = chromium_host::HostCtx {
        child: Mutex::new(windows::Win32::Foundation::HWND(std::ptr::null_mut())),
        buttons: Mutex::new(chromium_host::build_button_rects(width, 1.0)),
        on_close: Box::new(|| {}),
        on_window_action: Box::new(|a| {
            // 真正的动作在 wndproc 里做；这里留空，由宿主自己处理
            let _ = a;
        }),
        title: Mutex::new("DSH Nexus".into()),
    };

    let child_for_ready = chrome_hwnd;
    let result = chromium_host::run_host(
        "DSH Nexus",
        width,
        height,
        ctx,
        Box::new(move |hwnd| {
            // 窗口建好之后立刻嵌 Chromium
            BOOTING.store(false, std::sync::atomic::Ordering::SeqCst);
            let r = chromium_host::content_rect(hwnd);
            let child = windows::Win32::Foundation::HWND(child_for_ready as *mut _);
            if let Err(e) = chromium_host::embed_child(hwnd, child, r) {
                eprintln!("[nexus] 嵌入 Chromium 失败：{e}");
            } else {
                eprintln!("[nexus] Chromium 已嵌入宿主窗口，content={:?}", r);
            }
        }),
    );

    // 窗口关了，收尾
    proc_.shutdown();
    let pid = {
        let mut k = state.kernel.lock().unwrap();
        let pid = k.info.pid;
        if let Some(mut c) = k.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        pid
    };
    if pid != 0 {
        reap(pid);
    }

    result.map_err(|e| e.into())
}

/// 主屏工作区尺寸（去掉任务栏那块）。
///
/// Chromium 的 `--window-size` 是"包含边框的物理像素"，而我们的宿主窗口
/// 之后会 SetParent 把它拉成客户区大小，所以初值给工作区面积最省事——
/// 小屏不会撑出屏幕外，大屏也不会留一圈空。
#[cfg(windows)]
fn primary_workarea() -> (i32, i32) {
    use windows::Win32::Foundation::{RECT, POINT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    };
    unsafe {
        let pt = POINT { x: 0, y: 0 };
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let r: RECT = mi.rcWork;
            let w = (r.right - r.left).max(900);
            let h = (r.bottom - r.top).max(560);
            return (w, h);
        }
    }
    (1360, 880)
}

#[cfg(not(windows))]
fn primary_workarea() -> (i32, i32) {
    (1360, 880)
}

/// `%LOCALAPPDATA%\DSH Nexus\chromium`
fn default_chromium_profile() -> PathBuf {    std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("DSH Nexus")
        .join("chromium")
}

/// 轮询枚举进程窗口，找 `Chrome_WidgetWin_1` 类名的那个。
#[cfg(windows)]
fn wait_for_chrome_window(pid: u32, timeout: std::time::Duration) -> Option<isize> {
    use std::time::Instant;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextLengthW, IsWindowVisible,
    };

    struct Search {
        pid: u32,
        found: isize,
    }

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let s = &mut *(lparam.0 as *mut Search);
        let mut wnd_pid: u32 = 0;
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, Some(&mut wnd_pid));
        if wnd_pid != s.pid {
            return BOOL(1);
        }
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let n = GetClassNameW(hwnd, &mut buf);
        let name = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let title_len = GetWindowTextLengthW(hwnd);
        let is_target = name.starts_with("Chrome_WidgetWin_1");
        eprintln!(
            "[nexus] 候选窗口 hwnd=0x{:X} class={} title_len={}",
            hwnd.0 as usize, name, title_len
        );
        if is_target && title_len >= 0 {
            s.found = hwnd.0 as isize;
            return BOOL(0);
        }
        BOOL(1)
    }

    let deadline = Instant::now() + timeout;
    let mut fallback: isize = 0;
    while Instant::now() < deadline {
        // 1) 严格按 pid
        let mut s = Search { pid, found: 0 };
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut s as *mut Search as isize));
        }
        if s.found != 0 {
            return Some(s.found);
        }
        // 2) 退路：全桌面找可见的 Chrome_WidgetWin_1（pid 对不上也算）
        if fallback == 0 {
            unsafe extern "system" fn any_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let out = &mut *(lparam.0 as *mut isize);
                if !IsWindowVisible(hwnd).as_bool() {
                    return BOOL(1);
                }
                let mut buf = [0u16; 256];
                let n = GetClassNameW(hwnd, &mut buf);
                let name = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                if name.starts_with("Chrome_WidgetWin_1") {
                    *out = hwnd.0 as isize;
                    return BOOL(0);
                }
                BOOL(1)
            }
            let mut found: isize = 0;
            unsafe {
                let _ = EnumWindows(Some(any_cb), LPARAM(&mut found as *mut isize as isize));
            }
            fallback = found;
        }
        // 给 Chromium 一点时间把自己的窗口从"隐藏"变成"可见"
        if fallback != 0 {
            std::thread::sleep(std::time::Duration::from_millis(300));
            return Some(fallback);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    None
}

#[cfg(not(windows))]
fn wait_for_chrome_window(_pid: u32, _timeout: std::time::Duration) -> Option<isize> {
    None
}

/// `/nexus-ui` 的主机地址。WebView2 走自定义协议，Chromium 只能走 http。
const NEXUS_UI_HOST_WEBVIEW2: &str = "nexusasset://localhost";
#[allow(dead_code)]
const NEXUS_UI_HOST_HTTP: &str = "http://127.0.0.1";

/// 和 WebView2 的 `initialization_script` 等价的一段引导代码：
/// 先声明 `__NEXUS__`，再动态拉 `inject.js` 本体。
///
/// 之所以不直接把 inject.js 整段塞进 CDP：
///   1. inject.js 有 900+ 行，每次新文档都要重新编译，注入体积太大；
///   2. 用 `<script src>` 拉进来浏览器会缓存，脚本改动后只刷新页面即可生效；
///   3. 出错时能在 DevTools 里看到整洁的堆栈，而不是一坨 evaluate。
fn build_boot_script(ui_dir: &Path, kernel_origin: &str) -> String {
    // 注意：Chromium 模式下页面跑在内核 origin（http://127.0.0.1:<port>），
    // 外壳脚本只能从同一个 origin 拉，否则就是跨域 + 404。
    // WebView2 模式用 nexusasset:// 自定义协议，两者分开处理。
    let _ = ui_dir;
    format!(
        r#"(function(){{
  try {{
    if (window.top !== window) return;
    if (window.__NEXUS_SHELL_BOOTED__) return;
    window.__NEXUS_SHELL_BOOTED__ = true;
    window.__NEXUS__ = {{
      assetBase: "{origin}",
      engine: "chromium",
      devtoolsPort: {port}
    }};
    var s = document.createElement("script");
    s.src = "{origin}/inject.js?v=" + Date.now();
    s.async = false;
    s.onerror = function () {{ document.documentElement && document.documentElement.setAttribute("data-nx-boot-error", "inject.js 加载失败"); }};
    (document.head || document.documentElement).appendChild(s);
  }} catch (e) {{ /* 注入失败绝不影响主页面 */ }}
}})();"#,
        origin = kernel_origin.trim_end_matches('/'),
        port = std::env::var("NEXUS_DEVTOOLS_PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(0)
    )
}

pub fn run() {
    let state = AppState::new();
    let ui_dir = state.ui.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol("nexusasset", move |_app, req| {
            serve_ui(ui_dir.clone(), req)
        })
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            nexus_env,
            apply_settings,
            skin_css,
            wallpaper_url,
            wallpaper_data,
            open_wallpaper_dir,
            kernel_health,
            restart_kernel,
            window_control,
            toggle_devtools,
            open_external,
            kill_kernel,
            start_drag_window,
            list_plugins,
            read_plugin_source,
            install_plugin_copy,
            nexus_consent,
            setup_status,
            validate_dsh_root,
            set_material,
            pick_folder,
            create_desktop_shortcut,
            home_inspect,
            home_migrate,
        ])
        .setup(|app| {
            let state: State<AppState> = app.state();

            // —— 同意条款门禁 ——
            //
            // 启动页：每次都问「用哪个渲染内核」。首次启动时顺便给一份用户须知，
            // 提醒以后不再追问。想重新看条款：删掉 data/consent.json，或设
            // NEXUS_SKIP_CONSENT=0 强制重看。
            {
                let first_run = !consent_accepted(&state.data);
                eprintln!(
                    "[nexus] 启动页：等待用户选择渲染内核（首次启动 = {first_run}）"
                );
                let mut consent_builder =
                    WebviewWindowBuilder::new(app, "consent", WebviewUrl::App("consent.html".into()))
                        .title("DSH Nexus · 启动")
                        .inner_size(720.0, 820.0)
                        .min_inner_size(560.0, 640.0)
                        .resizable(true)
                        .center()
                        .decorations(false)
                        .transparent(false);

                // 启动页也开调试口，否则自动化测试没法点按钮
                if let Ok(port) = std::env::var("NEXUS_DEVTOOLS_PORT") {
                    if !port.is_empty() {
                        consent_builder = consent_builder
                            .additional_browser_args(&format!("--remote-debugging-port={port}"));
                    }
                }

                let window = consent_builder.build()?;
                let _ = window.set_focus();

                // nexus_consent 写入后置位这个标志，下面的等待线程据此放行
                CONSENT_OK.store(false, std::sync::atomic::Ordering::SeqCst);
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    let began = std::time::Instant::now();
                    loop {
                        if CONSENT_OK.load(std::sync::atomic::Ordering::SeqCst) {
                            break;
                        }
                        if began.elapsed() > std::time::Duration::from_secs(900) {
                            eprintln!("[nexus] 等待选择超时，退出");
                            std::process::exit(0);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(220));
                    }
                    eprintln!("[nexus] 用户已选择渲染内核，继续启动");
                    // 先把启动页关掉，否则它会和主窗口叠在一起
                    if let Some(w) = app_handle.get_webview_window("consent") {
                        let _ = w.close();
                    }
                    boot_after_consent(app_handle);
                });
                return Ok(());
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to build Nexus")
        .run(|app: &tauri::AppHandle, event: RunEvent| {
            // 启动页关掉之后、主窗口建好之前，Tauri 会认为「最后一个窗口没了」
            // 而自动退出。用 BOOTING 标志把这一小段窗口空窗期拦住。
            if BOOTING.load(std::sync::atomic::Ordering::SeqCst) {
                if let RunEvent::ExitRequested { api, .. } = &event {
                    api.prevent_exit();
                }
            }
            if let RunEvent::ExitRequested { .. } = event {
                let state: State<AppState> = app.state();
                let pid = {
                    let mut k = state.kernel.lock().unwrap();
                    let pid = k.info.pid;
                    if let Some(mut child) = k.child.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    pid
                };
                if pid != 0 {
                    reap(pid);
                }
            }
        });
}

/// 用户是否已经同意过条款。
///
/// 记在 `<data>/consent.json` 里；文件存在且 `accepted == true` 就算同意。
/// 想重新弹一遍：删掉这个文件即可。
fn consent_accepted(data: &Path) -> bool {
    let p = data.join("consent.json");
    let Ok(text) = std::fs::read_to_string(&p) else {
        return false;
    };
    text.contains("\"accepted\"") && text.contains("true")
}

/// 记下同意时间。
fn write_consent(data: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(data)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let body = format!(
        "{{\n  \"accepted\": true,\n  \"at\": {},\n  \"app\": \"DSH Nexus\"\n}}\n",
        ts
    );
    std::fs::write(data.join("consent.json"), body)
}

/// 同意条款后真正的启动流程（拉内核 + 建渲染窗口）。
///
/// 单独抽出来是因为「首次启动」要在用户点同意之后才走到这里 —— 两条入口
/// 共用同一段逻辑，避免以后改一处忘另一处。
fn boot_after_consent(app: tauri::AppHandle) {
    let state: State<AppState> = app.state();

    // 内核先拉起（首次 7~10s），期间窗口显示 splash
    let settings = state.settings.lock().unwrap().clone();
    let engine = settings.engine.clone();

    // ——— Chromium 路线：走自己的 Win32 宿主窗口 ———
    // Tauri 那边只留一个隐藏的 AppHandle 供命令调用，不建窗口。
    eprintln!("[nexus] 渲染内核 = {engine}");
    if engine == "chromium" {
        // ⚠ 不能在 setup 里同步跑：start_chromium_engine 会进 Win32 消息循环
        // 直到窗口关闭才返回，直接 return 会把 Tauri 的 setup 卡死，
        // 主线程永远走不到 run()，表现就是"进程活着但没有任何窗口"。
        // 所以内核 + Chromium + 宿主窗口全部丢到独立线程。
        let handle = app.clone();
        let settings_for_thread = settings.clone();
        std::thread::spawn(move || {
            if let Err(e) = start_chromium_engine(handle, settings_for_thread) {
                eprintln!("[nexus] chromium 内核启动失败：{e}");
            }
        });
        return;
    }

    // ——— WebView2 路线 ———
    spawn_webview2_window(app.clone(), &state);
}

/// 建 WebView2 主窗口（内核失败时退到 splash）。
fn spawn_webview2_window(app: tauri::AppHandle, state: &State<'_, AppState>) {
    let target = match spawn_kernel(&state.root.join("logs")) {
        Ok((info, child)) => {
            let url = info.url.clone();
            let mut k = state.kernel.lock().unwrap();
            k.info = info;
            k.child = Some(child);
            drop(k);
            match url.parse() {
                Ok(u) => WebviewUrl::External(u),
                Err(e) => {
                    eprintln!("[nexus] 内核 URL 解析失败：{e}");
                    WebviewUrl::App("splash.html".into())
                }
            }
        }
        Err(e) => {
            eprintln!("[nexus] kernel spawn failed: {e}");
            WebviewUrl::App("splash.html".into())
        }
    };

    let inject = include_str!("inject.js");
    let mut win_builder = WebviewWindowBuilder::new(&app, "main", target)
        .title("DSH Nexus")
        .inner_size(1360.0, 880.0)
        .min_inner_size(900.0, 560.0)
        .decorations(false)
        .transparent(true)
        .initialization_script(inject)
        .on_navigation(|u| {
            let s = u.as_str();
            // 只放行本机内核 + Tauri 自身 origin；其余导航交给系统浏览器
            s.starts_with("http://127.0.0.1:")
                || s.starts_with("http://localhost:")
                || s.starts_with("tauri://")
                || s.starts_with("https://tauri.localhost")
                || s.starts_with("http://tauri.localhost")
                || s.starts_with("http://nexusasset.localhost")
        });

    // 开发/排查用：设了 NEXUS_DEVTOOLS_PORT 就给 WebView2 开远程调试口。
    if let Ok(port) = std::env::var("NEXUS_DEVTOOLS_PORT") {
        if !port.is_empty() {
            win_builder =
                win_builder.additional_browser_args(&format!("--remote-debugging-port={port}"));
            println!("[nexus] WebView2 远程调试已开启：http://127.0.0.1:{port}/json");
        }
    }

    let win = match win_builder.build() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("[nexus] 创建主窗口失败：{e}");
            return;
        }
    };

    // 任务栏 / Alt+Tab / 窗口标题栏都用 Nexus 自己的图标。
    // 这里用 Window::set_icon 而不是 builder.icon()：后者取所有权，
    // 一旦失败就把 builder 吃掉了，后面 build() 没法用。
    match app_icon() {
        Some(icon) => match win.set_icon(icon) {
            Ok(()) => {}
            Err(e) => eprintln!("[nexus] 设置窗口图标失败：{e}"),
        },
        None => eprintln!("[nexus] 警告：未能从 exe 资源里取出窗口图标"),
    }

    win.set_focus().ok();

    // 主窗口已经在了，之后「没有窗口」才是真的该退出
    BOOTING.store(false, std::sync::atomic::Ordering::SeqCst);
}
