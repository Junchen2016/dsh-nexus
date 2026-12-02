# QUICKSTART · 三分钟跑起来

## 0. 前置

| 必需 | 说明 |
|---|---|
| Windows 10 1809+ / Windows 11 x64 | 只做 Windows 端，不处理 macOS |
| DeepSeek Harness 已安装 | Nexus 复用它的内核，**不打包** |
| WebView2 运行时 | Win11 自带；Win10 装一次 [Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) |
| Rust 1.77+ | 只构建时需要，运行免安装包不需要 |

检查 WebView2：

```powershell
(Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}').pv
```

---

## 1. 构建

```powershell
git clone <your-repo> dsh-nexus
cd dsh-nexus

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cd src-tauri
cargo build --profile nexus
```

产物：`src-tauri/target/nexus/dsh-nexus.exe`（约 18 MB）

> **为什么用 `--profile nexus` 而不是 `--release`？**
> `nexus` 是 `release` 的派生 profile，但把 `opt-level` 降到 0、关掉 LTO、
> `codegen-units=16`。日常编译 10 秒左右，而完整 release + LTO 要好几分钟，
> 且 `png` crate 在优化下偶发 `STATUS_STACK_BUFFER_OVERRUN`。
> 要出正式包再用：

```powershell
cargo build --release
```

---

## 2. 运行

```powershell
.\src-tauri\target\nexus\dsh-nexus.exe
```

首次启动会发生：

1. 探测 DSH 安装根（`NEXUS_DSH_ROOT` → Program Files → 各盘符常见目录）
2. 建独立 home：`%LOCALAPPDATA%\DSH Nexus\dsh-home`
3. 从官方 `~/.dsh/profiles/desktop` 播种一份 profile（只带插件实体）
4. 派生内核，等它打出 `dsh web: http://127.0.0.1:<port>/?token=…`
5. 窗口导航到该 URL

正常 10 秒内出界面。日志在 `logs/kernel.out.log` 与 `logs/kernel.err.log`。

---

## 3. 手动指定安装路径

如果自动探测失败：

```powershell
$env:NEXUS_DSH_ROOT = "D:\Program Files\DeepSeek Harness"
.\src-tauri\target\nexus\dsh-nexus.exe
```

或在界面里：设置 → 外观 → 内核信息（等首启向导接入后会直接在向导里选）。

目录校验规则：里面必须存在

```
<root>\resources\app\dsh\node_modules\@deepseek-ai\dsh\lib\bin.js
```

`validate_dsh_root` 命令会往上找 4 层，选到 `resources` 或 `resources/app` 也能救回来。

---

## 4. 开启液态玻璃

设置 → 外观 → 窗口材质 → **液态玻璃**。

- Win11 22H2+：走原生 Acrylic（真·实时模糊背后内容）
- Win10 / 远程桌面：自动退回纯 CSS 玻璃，视觉接近但更省 GPU

细节见 [LIQUID-GLASS.md](LIQUID-GLASS.md)。

---

## 5. 常见启动失败

| 现象 | 原因 | 处理 |
|---|---|---|
| 停在启动卡 | 内核没吐出带 token 的 URL | 看 `logs/kernel.err.log` |
| `找不到 dsh 入口` | 安装路径探测失败 | 设 `NEXUS_DSH_ROOT` |
| `realpath … ENOENT` 指向 `<install>\node_modules\@deepseek-ai\dsh` | 传成安装根了 | 内部应传 `resources/app/dsh`，见 ARCHITECTURE 坑 5 |
| `Command xxx not allowed by ACL` | `build.rs` 没声明 AppManifest | 见 ARCHITECTURE 坑 2 |
| 任务栏图标空白 | 用了 `from_app_icon_resource(256)` | 见 ARCHITECTURE 坑 6 |
| 窗口跟着一个黑框 | `windows_subsystem` 被条件属性包住 | 见 ARCHITECTURE 坑 7 |
| 壳层 UI 不出现 | 注入脚本早于 DOM | 见 ARCHITECTURE 坑 3 |

### 内核进程杀不干净

```powershell
Get-Process dsh-nexus -EA 0 | Stop-Process -Force
Get-CimInstance Win32_Process -Filter "Name='node.exe'" |
  Where-Object { $_.CommandLine -like '*dsh-desktop-host*' } |
  ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
```

node 会 fork 子进程，`taskkill /PID <pid> /T /F` 才是完整的树杀法。

---

## 6. 想共用官方数据怎么办

设置 → 外观 → 关掉「独立 home」。

之后 Nexus 直接读 `~/.dsh`，能看到官方桌面版的工作区、会话、账号——
**这也是上传免安装包前必须确认它默认关闭的原因。**
