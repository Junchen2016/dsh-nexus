# DSH Nexus

> **一个用 Rust + Tauri 2 重写的 DeepSeek Harness 桌面外壳。**
> 18 MB 单文件，双渲染内核（WebView2 / Chromium），液态玻璃、7 套皮肤、可换壁纸。
> 插件生态原样可用——因为它跑的就是官方内核。

<p align="center">
  <img src="docs/screenshot-appearance.png" width="860" alt="DSH Nexus 外观面板">
</p>

---

## 它是什么

DeepSeek Harness 的内核是一个 Node 进程（cordis 插件宿主 + typert RPC + Web 前端）。
官方桌面版用 Electron 把它套起来；**DSH Nexus 用 Rust 派生同一个内核进程，再用系统
WebView2（或完整 Chromium）显示它吐出的 `http://127.0.0.1:<port>/?token=…` 页面。**

**不重写内核，只换外壳。**

因为页面完全由内核渲染（`window.__DSH_BOOT__` 由 Host 注入），所以：

- 插件市场里的插件、Skills、MCP、工具、会话 —— **一个都不用改**；
- 内核升级跟着官方走，Nexus 不用追；
- 我们只负责 **窗口、皮肤、注入层**。

---

## 对比

| | 官方桌面版 | DSH Nexus |
|---|---|---|
| 运行时 | Electron（Chromium + Node 双份） | Tauri 2 + 系统 WebView2 |
| 安装体积 | 250 MB+ | **18 MB** 单 exe |
| 内存常驻 | 400 MB+ | **~90 MB** |
| 插件 | ✅ | ✅ 原样可用 |
| 皮肤 | 浅 / 深 | **7 套 + 液态玻璃** |
| 渲染内核 | 固定 | **每次启动可选 WebView2 / Chromium** |
| 数据 | 共享 `~/.dsh` | **默认独立 home，首次启动干净** |

---

## 功能

### 双渲染内核，每次启动选

启动页每次都会问一次：**WebView2**（轻快，系统组件）还是 **Chromium**（完整内核，
调试工具齐全）。选择只对本次生效，不动配置文件。

- **WebView2**：Tauri 原生窗口，`initialization_script` 注入壳层
- **Chromium**：Rust 侧 `CreateWindowExW` 建宿主窗口 + `SetParent` 嵌入 Chrome，
  壳层通过 CDP `Page.addScriptToEvaluateOnNewDocument` 注入，窗口控制走本地 HTTP 桥
  （Chromium 页面没有 Tauri IPC）

### 液态玻璃

不是简单的 `backdrop-filter: blur`，是三层堆出来的：

1. **模糊层** —— `blur(30px) saturate(1.9) brightness(1.06)`
2. **镜面层** —— 118° 斜向高光带 + 跟随鼠标的 `radial-gradient` 光斑（带惯性）
3. **厚度层** —— 四边渐变模拟玻璃棱边，`mix-blend-mode: screen`

支持 `feDisplacementMap` 的引擎上再叠一层 **SVG 折射**（`#nx-refract`）。
原生层走 Win11 Acrylic 拿系统级实时模糊，CSS 层负责质感；原生不可用时自动退纯 CSS。

鼠标高光是外壳自建的全屏 `#nx-liquid-mirror`，`rAF` 指数平滑跟随，
速度越快拉伸越大；任何模态层出现时自动隐藏，不糊住设置面板。

### 7 套皮肤

全部通过重写 DSH 的 `--dsw-alias-*` 设计令牌实现，插件零感知：

`aurora` 冷蓝紫 · `graphite` 纯灰 · `ember` 暖橙 · `jade` 护眼绿 ·
`daylight` 浅色纸感 · `obsidian` 纯黑 OLED · `sakura` 樱粉

配合密度、圆角、字号、发光强度、动效档位实时调节。

### 壁纸

铺在整窗最底层，所有玻璃面板浮在它上面。支持：

- 内侧 `ui/wallpaper.jpg` 默认图，`ui/wallpapers/` 下放多张即可切换
- 亮度 / 模糊 / 压暗强度三个滑块
- 「打开壁纸目录」直接跳到文件夹

### 外观面板

标题栏右侧滑出的全高抽屉（不挡内容、不产生页面滚动），或者直接走 `Ctrl+,`。

### 数据隔离

- 默认 `%LOCALAPPDATA%\DSH Nexus\dsh-home`，**与官方 `~/.dsh` 完全隔离**
- 首次启动自动播种一份 profile（只带插件实体，**不带** `sessions` / `memory` /
  `workbench` / `.credentials.yaml`）
- 每次启动清理 profile 里残留的用户态目录，保证不会看到别人的会话
- 想让 Nexus 直接共用官方数据？设置里关掉「独立 home」即可

### 安装路径

免安装版会探测 DSH 安装根（`NEXUS_DSH_ROOT` / Program Files / 各盘符常见目录），
探测不到时在设置里手动填，`validate_dsh_root` 会校验目录里确实有 `resources/app/dsh`。

---

## 三分钟跑起来

```powershell
git clone <your-repo> dsh-nexus
cd dsh-nexus
cargo build --profile nexus
.\src-tauri\target\nexus\dsh-nexus.exe
```

**前置**：Windows 10 1809+ / 11 x64、已安装 DeepSeek Harness、WebView2 运行时
（Win11 自带）。

详见 [QUICKSTART.md](QUICKSTART.md)。

---

## 仓库结构

```
src-tauri/
  src/lib.rs          主逻辑：内核派生、窗口、设置、Tauri 命令
  src/inject.js       壳层注入脚本（WebView2 走 include_str!，Chromium 走 HTTP）
  src/chromium*.rs    Chromium 内嵌：进程派生、CDP、Win32 宿主窗口
  src/cdp.rs          极简 CDP 客户端（WebSocket，无第三方依赖）
  build.rs            同步 ui/inject.js + 生成自定义命令的 ACL 权限
ui/
  skin.css            7 套皮肤令牌 + 液态玻璃 v3 + 抽屉/标题栏样式
  wallpaper.css       壁纸层 + 鼠标镜面高光层
  consent.html        启动页：选渲染内核 + 首次启动条款
plugin/               可选的 DSH 插件（外壳关掉也不影响皮肤/壁纸）
docs/                 架构、液态玻璃实现、发布检查、截图
scripts/              CDP 调试与发布前凭据扫描
```

---

## 文档索引

| 文档 | 讲什么 |
|---|---|
| [QUICKSTART.md](QUICKSTART.md) | 构建、运行、常见启动失败 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 进程模型、注入通道、Tauri 命令表、ACL 必要性 |
| [docs/LIQUID-GLASS.md](docs/LIQUID-GLASS.md) | 液态玻璃的三层实现与降级策略 |
| [docs/PUBLISH.md](docs/PUBLISH.md) | 发布前必须过的检查（凭据、授权、商标） |

---

## 踩过的坑（给后来人）

1. **stdout 别走管道。** `node` 检测到非 tty 管道会改缓冲行为，`dsh web:` 那行拿不到。
   重定向到文件就和手工 `node … > log` 完全一致。
2. **Tauri 2.11+ 的 ACL 对远程 origin 也生效。** 内核页面是 `http://127.0.0.1:*`，
   属于 remote origin；`build.rs` 必须用 `AppManifest::new().commands(COMMANDS)`
   声明命令（`COMMANDS` 必须 `const`，用 `let` 报 `E0597`），否则全部
   `Command xxx not allowed by ACL`。
3. **`initialization_script` 早于 DOM。** 直接 `document.head.appendChild` 会静默抛错，
   整个壳层挂不上；要用 `MutationObserver` 等 body/head 就绪。
4. **双层标题栏。** DSH 在 Windows 下自己用 `--dsh-windows-titlebar-height` 给
   `.frame` 加 padding 并画拖拽条；接管时要把它置 `0px`。
5. **desktop-host 的 `argv[2]` 是 `runtimeDir`，不是安装根。** 传安装根会让它去
   `<install>/node_modules/@deepseek-ai/dsh` 找包，直接 `ENOENT`。正确值是
   `<install>/resources/app/dsh`。
6. **窗口图标不能用 `from_app_icon_resource(256)`。** ico 里 256 帧是 PNG 压缩存储，
   取不到就 `Err` → 任务栏空白。用模块级自由函数
   `tauri::image::default_window_icon_from_app_icon_resource()`，它按 DPI 选帧。
7. **`--profile nexus` 是 release 派生 profile，仍带 `debug_assertions`。**
   `cfg_attr(not(debug_assertions), windows_subsystem = "windows")` 会失效，
   黑框一直跟着窗口。改成无条件的 `#![windows_subsystem = "windows"]`。
8. **壳层浮层必须 `position: fixed` 且内联钉死。** 一旦被算成 `relative`，它就会
   作为普通块流进 `body`，把文档撑到 2500px —— 表现为「一进窗口要先往下滑才能看到
   聊天」。而且 `transform: none !important` 和过渡动画的插值冲突，会被判成无效值
   回退到 `translateX(100%)`，所以内联同步时**不能加 `!important`**。
9. **`WebviewWindowBuilder::icon()` 取所有权。** `match` 里在失败分支前调用会触发
   "use of moved value"；改成先 `build()` 再 `set_icon()`。
10. **启动页关掉后进程会退出。** Tauri 认为「最后一个窗口没了」就直接退出。
    用 `BOOTING` 原子标志 + `RunEvent::ExitRequested { api } => api.prevent_exit()`
    拦住窗口空窗期。
11. **用 `PowerShell` 读 UTF-8 中文脚本会被按 GBK 解码。** `node --check` 报
    `SyntaxError: Unexpected identifier` 时先怀疑编码，别怀疑语法。

---

## 授权

MIT —— 见 [LICENSE](LICENSE)。

第三方声明见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)。

> DSH Nexus 是**独立第三方外壳**，与 DeepSeek 官方无关联、未获其背书。
> DeepSeek Harness 内核本体不随本仓库分发，需用户自行安装。
