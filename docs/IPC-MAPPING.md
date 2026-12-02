# DSH Desktop IPC → Nexus(Tauri 2) 映射表

> 审计对象：`K:\dshlujin\resources\app\lib\main.js`（849,620 B）
> 目标：Nexus 自研外壳（Rust/Tauri 2 + WebView2）要接管的能力清单。
> 结论先行：**这份 IPC 表大部分不需要迁**——它们是 DSH Desktop 自带渲染页（welcome / update-dialog / mandatory-update / policy-login）与 Electron 主进程之间的私有协议。Nexus 的渲染页是 dsh 内核自己吐的 Web GUI，只用 HTTP/WS 与内核通信，Electron IPC 一个都不碰。

---

## 一、先分清三类通道

| 类别 | 通道 | Nexus 要不要迁 | 原因 |
|---|---|---|---|
| **A. 内核业务（HTTP/WS）** | `dsh-api-gateway`、`/plugins`、`/pty`、typert Remote | 不迁，原样复用 | 内核是 Node，端口直连即可。这是"插件照样用"的命门 |
| **B. 桌面壳能力** | 窗口/文件/剪贴板/拖拽/快捷键/菜单/更新/主题 | 按需迁（见下） | 这才是 Rust 该干的活 |
| **C. 自带页私有协议** | `WELCOME_IPC`、`UPDATE_DIALOG_IPC`、`MANDATORY_IPC`、`PLATFORM_IPC` | 不迁 | Nexus 不用 Electron 的 welcome/更新弹窗，自建 splash + 自建更新 |

---

## 二、B 类逐条映射表

| Electron 通道（ipcMain.handle） | 作用 | Nexus 现状 | Tauri 对应物 |
|---|---|---|---|
| `dsh-desktop:boot` | 首次引导（API Key/协议） | 不需要 | 内核自带引导页 |
| `dsh-desktop:enter-workspace` | 进工作区 | 不需要 | 内核路由 |
| `dsh-desktop:onboarding-active` / `onboarding-api-key` | 引导态查询/存 key | 不需要 | `dsh-settings` 自己管 |
| `dsh-desktop:boot-failed` | 引导失败上报 | 部分需要 | `nexus_env` + splash 的 `?failed=` |
| `dsh-desktop:directory-pick` | 选目录 | **待迁（高优先）** | `tauri-plugin-dialog` 的 `open({directory:true})` |
| `dsh-desktop:file-save` | 另存文件 | **待迁（高优先）** | `tauri-plugin-dialog` `save()` + `fs::write` |
| `dsh-desktop:clipboard-image-read` | 读剪贴板图片 | **待迁（高优先）** | `arboard` crate 或 `tauri-plugin-clipboard-manager` |
| `dsh-desktop:file-drag-prepare` / `-cancel` / `-start` / `-release` | 原生文件拖拽出窗口 | 待迁（中） | Tauri 2 `DragDropEvent` + `start_drag`（需 `tauri-plugin-drag`) |
| `dsh-desktop:shortcuts-get` / `-edit` / `-input` / `-changed` / `-recording` / `-close-window` | 快捷键录制与注册 | **部分已迁**：inject.js 里 Ctrl+K / Ctrl+Shift+K / F11 / F12 | `tauri-plugin-global-shortcut`（全局）+ 页面内 keydown（局部） |
| `dsh-desktop:window-fullscreen` | 切全屏 | **已迁**：`window_control("fullscreen")` | `WebviewWindow::set_fullscreen(!is_fullscreen)` |
| `dsh-desktop:windows-appearance` | 读 Windows 主题色 | 待迁（低） | `window-vibrancy` + 注册表 `AppsUseLightTheme` |
| `dsh-desktop:native-theme-set` | 设原生主题 | 不需要 | 皮肤层 `ui/skin.css` 已接管 |
| `dsh-desktop:windows-menu` | 原生菜单 | 不需要 | Nexus 用命令面板替代（Ctrl+K） |
| `dsh-desktop:device-info` | 设备指纹 | 待迁（低） | `sysinfo` crate |
| `dsh-desktop:locale-bootstrap` / `-changed` | 语言引导 | 不需要 | WebView2 跟随系统 |
| `dsh-desktop:updates-channel-get` / `-set` / `-changed` / `-status` / `-open` / `-presentation` | electron-updater 通道 | 待迁（后期） | `tauri-plugin-updater` + 自签 manifest |
| `dsh-desktop:browser-acquire` / `-release` / `-open-requested` | 内置浏览器 webview 池 | **待迁（高，花样点）** | Tauri 多 `WebviewWindow` 或 `tauri-plugin-webview`，共享 `persist:` profile |
| `MANDATORY_IPC.action` / `.status` | 强制更新 | 不需要 | Nexus 自己的更新策略 |
| `UPDATE_DIALOG_IPC.respond` / `.status` | 更新弹窗 | 不需要 | 同上 |
| `WELCOME_IPC.*`（analytics/copyLink/saveApiKey/skip/start/takeNotice/cancel/analyticsEnabled） | 首启欢迎页 | 不需要 | `ui/splash.html` |
| `PLATFORM_IPC.bootstrap` / `.bounds` / `.close` / `.open` | 平台账号（登录态） | **需要** | 若要沿用 DeepSeek 账号体系，改为 `dsh-api-*` 的登录路由；否则降级为纯本地 |

---

## 三、Electron 专属机制 → Tauri 对应

| 机制 | Electron 实现 | Tauri 2 对应 | 说明 |
|---|---|---|---|
| 来源校验 | `SCHEME="dsh-app"` + `assertDesktopSender(event, hostnames)` + `event.senderFrame.url` | `capabilities/*.json` + `WebviewUrl` 白名单 + `on_navigation` 回调 | 我在 `lib.rs` 的 `on_navigation` 已只放行 `http://127.0.0.1:` 与 `tauri://`/`tauri.localhost` |
| 渲染前注入 | `lib/preload-app.cjs`（140 KB，`contextBridge`） | `initialization_script(include_str!("inject.js"))` | 已实现，`src-tauri/src/inject.js` |
| 自定义协议 | `protocol.registerSchemesAsPrivileged` + `dsh-app://` | `tauri://localhost` 或 `register_uri_scheme_protocol` | 未用；皮肤 CSS 走 `skin_css` 内联注入，绕开 CSP |
| 窗口透明/材质 | `backgroundMaterial:'acrylic'` | `WebviewWindowBuilder::effects(Effects::Acrylic)`（`window-vibrancy`） | 待接 |
| 子进程 | `child_process.spawn` | `std::process::Command` 或 `tauri-plugin-shell` sidecar | 我用的裸 `Command`，更可控（能 `taskkill /T` 杀树） |
| 更新器 | `electron-updater` + `harness.deepseek.com` 强更 | `tauri-plugin-updater` + 自签 manifest | 强更策略需重写 |
| 打包体积 | Electron 45 ≈ **250 MB** 骨架 | Tauri ≈ **3–10 MB**（用系统 WebView2） | 这就是"Electron 慢"的根因 |

---

## 四、性能账（用户关心的"Electron 慢"）

| 指标 | Electron 45 | Tauri 2 + WebView2 |
|---|---|---|
| 空壳安装体积 | ~250 MB（每装一个 app 一份 Chromium） | ~3–10 MB（复用系统 WebView2 158.0.4370.45） |
| 冷启动（空窗） | 1.2–2.5 s（起 Chromium 多进程 + V8 快照） | 0.3–0.8 s（起 WebView2 host） |
| 常驻内存（空窗） | 180–320 MB（main + GPU + utility + renderer × N） | 60–120 MB |
| 渲染引擎 | 自带 Chromium（版本随 Electron 锁死） | 系统 Edge WebView2（自动跟新） |
| 进程数 | 5+（每条 `webviewTag` 再 +1） | 2–3（内核 node 进程另算） |

> 注：**dsh Node 内核本身的内存/启动开销两者相同**，因为它是同一个 sidecar。Electron 的劣势全部落在"外壳"这一层——所以只换外壳、不动内核，正是收益最大、风险最小的做法。
