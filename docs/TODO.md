# DSH Nexus 待办队列

> 状态随开发推进更新。`[x]` 已完成，`[~]` 进行中，`[ ]` 待办。

## 双渲染内核（用户 m02942 / m02224）

- [x] **WebView2 内核**（默认）：Tauri `WebviewWindowBuilder` + `initialization_script(inject.js)`，外壳脚本编译进 exe。
- [x] **Chromium 内核**（可选）：`--app=<url>` 起独立 Chrome、CDP 拿 `webSocketDebuggerUrl`、Win32 宿主窗口 `SetParent` 嵌入。
  - 关键修复：`.setup()` 里必须 `std::thread::spawn` 跑 `start_chromium_engine`，否则 Win32 消息循环会卡死 Tauri 主线程。
  - 关键修复：`fetch_browser_ws` 的 `read_to_string` 会等 chunked 连接关闭而永久阻塞，改为「读到含 webSocketDebuggerUrl 的完整 JSON 就停」+ 900ms 读超时 + `dechunk`。
  - 关键修复：Chromium 没有 `initialization_script`，改用 CDP `Page.addScriptToEvaluateOnNewDocument` + 导航监听重新注入。
  - 关键修复：Chromium 页面无 Tauri IPC → `skin_css` 改走本地 HTTP（`spawn_ui_server`），窗口控制走 `/__nexus/win?action=`。
- [x] **选择入口**：「设置 → 外观 → 渲染内核」下拉（WebView2 原生 / Chromium 内嵌）。

## 界面（用户 m02764「要亮眼」）

- [x] 7 套皮肤（Aurora / Graphite / Ember / Jade / Daylight / Obsidian / Sakura），全部走 DSH 设计令牌重写，插件零感知。
- [x] 密度 / 圆角 / 字号 / 发光 / 动效 独立调节。
- [x] **液态玻璃 v3**：`backdrop-filter: url(#nx-refract) blur(30px) saturate(190%) brightness(1.06)` + 118deg 镜面高光带 + 四边玻璃厚度 + 26s 流纹动画。
- [x] **实时鼠标高光**：`#nx-liquid-mirror` 三层（热点 / 色散环 / 液滴），rAF 指数平滑 + 速度驱动的拉伸。
- [x] **壁纸层**：`#nx-wallpaper` 铺底 + 压暗 veiling + 可换图（`ui/wallpapers/` 或「打开壁纸目录」）+ 亮度 / 模糊 / 压暗三个滑杆。
- [x] 外壳标题栏：品牌、命令面板 / 外观 / 插件入口、窗口三按钮、内核状态点。

## 外壳与插件解耦（用户 m02942「免得被用户关了」）

- [x] 皮肤、液态玻璃、壁纸全部由外壳 `inject.js` 注入，**插件关掉也不掉样式**。
- [x] 插件 `dsh-nexus-appearance` 只负责「设置 → 外观」的设置界面（原生 `settings.section`）。
- [x] 两套注入不撞 id（外壳 `nx-shell-*`，插件 `nexus-skin`）。

## 待办

- [ ] 插件副本按钮（`install_plugin_copy` 后端就绪，前端未接）。
- [ ] 启动同意条款 + 登录 DeepSeek（像官方桌面版）。
- [ ] 免安装版启动时自选 DSH 安装路径（现在靠自动探测 + `NEXUS_DSH_ROOT`）。
- [ ] 独立干净 profile，去掉用户工作区/会话历史。
- [ ] `git init` + 首次提交。
- [ ] README 数字口径按实测修正（exe 体积 / 常驻内存）。
- [ ] Chromium 模式的 DevTools 快捷键（F12）接到 CDP。
