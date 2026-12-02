// Nexus Harness · 壳层注入
// ============================================================================
// WebView2 的 initialization_script 在「页面还没解析出任何 DOM」时执行，
// 那一刻 document.head 为 null —— 早期版本直接 appendChild 就会静默抛错，
// 导致整个壳层 UI 消失。所以这里所有 DOM 操作都必须先进 ensureDom()。
//
// 三方通信：window.__TAURI_INTERNALS__.invoke('命令名', 参数)
// ============================================================================
(() => {
  'use strict'
  if (window.__NX_INJECTED__) return
  window.__NX_INJECTED__ = true

  const TITLEBAR_H = 38

  const invoke = (cmd, args) => {
    const t = window.__TAURI_INTERNALS__
    if (!t || !t.invoke) return Promise.reject(new Error('tauri bridge missing'))
    return t.invoke(cmd, args || {})
  }

  const ICON = {
    palette:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><circle cx="8.8" cy="10" r="1.05" fill="currentColor" stroke="none"/><circle cx="15.2" cy="10" r="1.05" fill="currentColor" stroke="none"/><path d="M8.4 14.4c.95 1.15 2.2 1.7 3.6 1.7s2.65-.55 3.6-1.7"/></svg>',
    sliders:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M4 7h9M17 7h3M4 12h4M12 12h8M4 17h11M19 17h1"/><circle cx="15" cy="7" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="17" cy="17" r="2"/></svg>',
    plug:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M9 2.5v4.2M15 2.5v4.2"/><path d="M6.4 6.7h11.2v4.1a5.6 5.6 0 0 1-11.2 0V6.7Z"/><path d="M12 16.4V21"/></svg>',
    terminal:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2.8" y="4.2" width="18.4" height="15.6" rx="2.6"/><path d="m6.8 9.6 2.9 2.4-2.9 2.4M12.6 14.4h4.4"/></svg>',
    gear:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M12 2.8v2.6M12 18.6v2.6M4.9 4.9l1.85 1.85M17.25 17.25l1.85 1.85M2.8 12h2.6M18.6 12h2.6M4.9 19.1l1.85-1.85M17.25 6.75l1.85-1.85"/></svg>',
    globe:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3c2.4 2.5 3.6 5.6 3.6 9s-1.2 6.5-3.6 9c-2.4-2.5-3.6-5.6-3.6-9S9.6 5.5 12 3Z"/></svg>',
    spark:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3.2 13.9 9l5.8 1.9-5.8 1.9L12 18.6l-1.9-5.8L4.3 10.9 10.1 9 12 3.2Z"/><path d="M18.4 16.6l.8 2.3 2.3.8-2.3.8-.8 2.3-.8-2.3-2.3-.8 2.3-.8.8-2.3Z" opacity=".55"/></svg>',
    min: '<svg viewBox="0 0 12 12" fill="none"><path d="M2.3 6h7.4" stroke="currentColor" stroke-width="1.05" stroke-linecap="round"/></svg>',
    max: '<svg viewBox="0 0 12 12" fill="none"><rect x="2.6" y="2.6" width="6.8" height="6.8" rx="1.5" stroke="currentColor" stroke-width="1.05"/></svg>',
    restore:
      '<svg viewBox="0 0 12 12" fill="none"><rect x="2.2" y="3.9" width="5.9" height="5.9" rx="1.4" stroke="currentColor" stroke-width="1.05"/><path d="M4.1 3.6V2.9c0-.5.4-.9.9-.9h3.7c.5 0 .9.4.9.9v3.7c0 .5-.4.9-.9.9h-.7" stroke="currentColor" stroke-width="1.05" stroke-linecap="round"/></svg>',
    close:
      '<svg viewBox="0 0 12 12" fill="none"><path d="m2.8 2.8 6.4 6.4M9.2 2.8 2.8 9.2" stroke="currentColor" stroke-width="1.05" stroke-linecap="round"/></svg>',
    check: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m4.5 12.5 5 5L19.5 7"/></svg>',
  }

  const SKINS = [
    { id: 'aurora', label: 'Aurora', sub: '冷蓝紫', sw: 'linear-gradient(135deg,#080a11,#1a2242 45%,#6f8bff 78%,#a86bff)' },
    { id: 'graphite', label: 'Graphite', sub: '纯灰', sw: 'linear-gradient(135deg,#0d0d0e,#1e1e20 55%,#9aa0aa)' },
    { id: 'ember', label: 'Ember', sub: '暖橙', sw: 'linear-gradient(135deg,#0e0907,#2e1e16 50%,#ff8a4c 80%,#ffc46b)' },
    { id: 'jade', label: 'Jade', sub: '护眼绿', sw: 'linear-gradient(135deg,#050d0a,#16291f 52%,#34d39b)' },
    { id: 'daylight', label: 'Daylight', sub: '浅色纸感', sw: 'linear-gradient(135deg,#f7f8fa,#e2e8f4 55%,#2f6df6)' },
    { id: 'obsidian', label: 'Obsidian', sub: '纯黑 OLED', sw: 'linear-gradient(135deg,#000,#0b0b0d 55%,#7d8bff)' },
    { id: 'sakura', label: 'Sakura', sub: '樱粉', sw: 'linear-gradient(135deg,#0f090c,#331f29 52%,#ff7fa8)' },
  ]
  const DENSITIES = [
    { id: 'compact', label: '紧凑' },
    { id: 'cozy', label: '标准' },
    { id: 'roomy', label: '宽松' },
  ]
  const MOTIONS = [
    { id: 'full', label: '完整' },
    { id: 'reduced', label: '精简' },
    { id: 'off', label: '关闭' },
  ]
  const MATERIALS = [
    { id: 'liquid', label: '液态玻璃' },
    { id: 'mica', label: 'Mica' },
    { id: 'acrylic', label: '亚克力' },
    { id: 'none', label: '无' },
  ]

  let state = {
    skin: 'aurora',
    density: 'cozy',
    radius: 1,
    font_scale: 1,
    font: '',
    glow: 1,
    motion: 'full',
    material: 'liquid',
    showStatusBar: false,
    // 壁纸：默认开启，图片来自外壳 ui/wallpaper.jpg（用户可在设置里换成自己的路径）
    wall: {
      enabled: true,
      image: '',
      opacity: 1,
      blur: 0,
      veil: 0.42,
      scale: 1.06,
    },
  }

  // ── DOM 就绪 ──────────────────────────────────────────────────────────────
  function ensureDom(fn) {
    const boot = () => {
      if (!document.body || !document.head) return false
      fn()
      return true
    }
    if (boot()) return
    const obs = new MutationObserver(() => {
      if (boot()) obs.disconnect()
    })
    obs.observe(document, { childList: true, subtree: true })
  }

  // ── 皮肤应用 ──────────────────────────────────────────────────────────────
  function applySkin(s) {
    if (!s) return
    state = Object.assign({}, state, {
      skin: s.skin || state.skin,
      density: s.density || state.density,
      radius: s.radius ?? state.radius,
      font_scale: s.font_scale ?? s.fontScale ?? state.font_scale,
      font: s.font ?? state.font,
      glow: s.glow ?? state.glow,
      motion: s.motion || state.motion,
      material: s.material || state.material,
      showStatusBar: s.showStatusBar ?? state.showStatusBar,
      wall: s.wall ? Object.assign({}, state.wall, s.wall) : state.wall,
    })
    const html = document.documentElement
    html.setAttribute('data-nx-skin', state.skin)
    html.setAttribute('data-nx-density', state.density)
    html.setAttribute('data-nx-motion', state.motion)
    html.setAttribute('data-nx-material', state.material)
    html.style.setProperty('--nx-radius-scale', String(state.radius))
    html.style.setProperty('--nx-font-scale', String(state.font_scale))
    html.style.setProperty('--nx-glow', String(state.glow))
    // DSH 自带 Windows 标题栏高度归零，避免双层标题栏 + 内容下移两次
    html.style.setProperty('--dsh-windows-titlebar-height', '0px')
    if (state.font) {
      html.style.setProperty('--dsh-font-family-text', state.font)
      html.style.setProperty('--dsw-font-family', state.font)
    } else {
      html.style.removeProperty('--dsh-font-family-text')
      html.style.removeProperty('--dsw-font-family')
    }
    syncDrawer()
    applyMaterial()
    applyWallpaper()
  }

  // ── 窗口材质 ──────────────────────────────────────────────────────────────
  // 原生那层（Mica/Acrylic）由 Rust 侧 set_material 设置；
  // 液态玻璃的折射高光/边缘光/噪点在 CSS 里，靠 html[data-nx-material] 分流。
  let lastMaterial = ''
  function applyMaterial() {
    if (state.material === lastMaterial) return
    lastMaterial = state.material
    invoke('set_material', { material: state.material })
      .then((r) => {
        // 返回值形如 "liquid:native" / "liquid:css"
        const mode = String(r || '').split(':')[1] || 'css'
        document.documentElement.setAttribute('data-nx-material-mode', mode)
      })
      .catch(() => {
        document.documentElement.setAttribute('data-nx-material-mode', 'css')
      })
  }

  // ── 样式加载：一律内联，不依赖任何自建协议 ─────────────────────────────
  //
  // 皮肤和液态玻璃必须由外壳自己注入，不能挂在插件上——插件可以被用户在
  // 「插件」页一键关掉，外观基线不能因此整个塌掉。
  //
  // 为什么不走 nexusasset://：WebView2 把跨协议请求交给页面 CSP 判定，而
  // DSH 的页面带着 img-src / style-src 白名单，自建协议直接被拒（实测
  // fetch 与 <link> 都失败）。所以统一走 invoke 取文本内联进 <style>，
  // 这条路只受 ipc 通行规则约束，不会踩 CSP。
  function loadCss() {
    // 用外壳专属 id：内核侧的 nexus-host 插件也会塞一个 id="nexus-skin" 的
    // 链接进来，撞 id 会让我们的注入被跳过。这里一律用 nx-shell-* 前缀。
    return Promise.all([
      loadStyleSheet('nx-shell-skin', 'skin.css'),
      loadStyleSheet('nx-shell-wallpaper', 'wallpaper.css'),
    ])
  }

  function loadStyleSheet(id, file) {
    if (document.getElementById(id)) return Promise.resolve()
    return inlineCss(id, file)
  }

  async function inlineCss(id, file) {
    try {
      let css = null
      // 1) 首选 Tauri 命令（WebView2 模式）
      if (window.__TAURI_INTERNALS__) {
        try {
          css = await invoke('skin_css', { file })
        } catch (_) {
          css = null
        }
      }
      // 2) Chromium 模式：没有 Tauri IPC，直接走外壳起的 HTTP 服务
      if (!css || css.length < 100) {
        const host = (window.__NEXUS__ && window.__NEXUS__.assetBase) || ''
        if (host) {
          const r = await fetch(host + '/' + file, { cache: 'no-cache' })
          if (r.ok) css = await r.text()
        }
      }
      if (!css || css.length < 100) return
      const el = document.createElement('style')
      el.id = id
      el.dataset.file = file
      el.textContent = css
      document.head.appendChild(el)
    } catch (e) {
      console.warn('[nexus] inline css failed', file, e)
    }
  }

  // ── 真拖拽：CSS 的 -webkit-app-region 在 WebView2 无效，必须交给 Rust ────
  function wireDrag(el) {
    // 捕获阶段拦，避免页面自己 stopPropagation 把拖拽吃掉
    el.addEventListener(
      'pointerdown',
      (e) => {
        if (e.button !== 0) return
        // 按钮、输入框等交互控件不触发拖拽
        if (e.target.closest('button, input, select, textarea, a, .nx-no-drag')) return
        try {
          invoke('start_drag_window').catch(() => {})
        } catch (_) {}
        // 让系统接管拖拽，别让页面继续处理这次按下
        e.preventDefault()
      },
      true,
    )

    el.addEventListener(
      'pointerdown',
      (e) => {
        if (e.button !== 0 || e.detail !== 2) return
        if (e.target.closest('button, input, select, textarea, a')) return
        e.preventDefault()
      },
      true,
    )

    el.addEventListener('dblclick', (e) => {
      if (e.target.closest('button, input, select, textarea, a')) return
      e.preventDefault()
      windowControls('maximize')
    })
  }

  // ── 鼠标跟随镜面高光 ─────────────────────────────────────────────────────
  // 同样由外壳负责：插件被关掉，这层玻璃「会跟着动」的感觉不能丢。
  let mirrorStarted = false
  function mountMirror() {
    if (mirrorStarted) return
    if (!document.body) return
    if (!document.getElementById('nx-liquid-mirror')) {
      const m = document.createElement('div')
      m.id = 'nx-liquid-mirror'
      m.innerHTML = '<i></i>'
      m.setAttribute('aria-hidden', 'true')
      document.body.appendChild(m)
    }
    mirrorStarted = true
    if (window.__nxMirrorBound) return
    window.__nxMirrorBound = true

    let tx = 50
    let ty = 40
    let cx = 50
    let cy = 40
    let px = 50
    let py = 40
    let vx = 0
    let vy = 0
    let scale = 1
    let raf = 0

    const reduce = () =>
      document.documentElement.getAttribute('data-nx-motion') === 'off' ||
      (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches)

    const tick = () => {
      raf = 0
      const w = window.innerWidth || 1
      const h = window.innerHeight || 1
      tx = Math.max(0, Math.min(100, tx))
      ty = Math.max(0, Math.min(100, ty))
      cx += (tx - cx) * 0.12
      cy += (ty - cy) * 0.12
      // 速度驱动拉伸：鼠标甩得越快，光斑越扁越长，停下来就圆回去
      vx = vx * 0.82 + (cx - px) * 26
      vy = vy * 0.82 + (cy - py) * 26
      px = cx
      py = cy
      const speed = Math.min(1, Math.sqrt(vx * vx + vy * vy) * 3.2)
      scale += (1 + speed * 0.42 - scale) * 0.22
      const html = document.documentElement
      html.style.setProperty('--nx-px', cx.toFixed(2) + '%')
      html.style.setProperty('--nx-py', cy.toFixed(2) + '%')
      html.style.setProperty('--nx-lx', cx.toFixed(2) + '%')
      html.style.setProperty('--nx-ly', cy.toFixed(2) + '%')
      html.style.setProperty('--nx-ls', scale.toFixed(3))
      if (Math.abs(tx - cx) > 0.02 || Math.abs(ty - cy) > 0.02 || Math.abs(scale - 1) > 0.004) {
        raf = requestAnimationFrame(tick)
      }
    }

    const onMove = (e) => {
      if (reduce()) return
      // 有任何模态层（设置面板 / 弹窗 / 抽屉）打开时，整屏高光会糊住内容，直接不显示
      if (hasModal()) {
        const mm = document.getElementById('nx-liquid-mirror')
        if (mm) mm.style.opacity = '0'
        return
      }
      const w = window.innerWidth || 1
      const h = window.innerHeight || 1
      tx = (e.clientX / w) * 100
      ty = (e.clientY / h) * 100
      const m = document.getElementById('nx-liquid-mirror')
      if (m) m.style.opacity = '1'
      if (!raf) raf = requestAnimationFrame(tick)
    }

    // 模态层探测：DSH 的设置在 [class*=_panel] 里，插件抽屉是 .nx-drawer，
    // 弹窗是 [role=dialog]。有任何一个可见就认为「有东西压在页面上」。
    const hasModal = () => {
      if (document.querySelector('.nx-drawer,.nx-plugins,.nx-palette')) return true
      const dialogs = document.querySelectorAll('[role=dialog],[class*=_overlay],[class*=_dialog]')
      for (const d of dialogs) {
        if (d.offsetParent !== null && d.getBoundingClientRect().width > 200) return true
      }
      return false
    }

    window.addEventListener('pointermove', onMove, { passive: true })
    document.addEventListener('mouseleave', () => {
      const m = document.getElementById('nx-liquid-mirror')
      if (m) m.style.opacity = '0.55'
    })
  }

  // ── 壁纸层 ────────────────────────────────────────────────────────────────
  // 由外壳自己铺，不经过插件：用户把「外观」插件关掉，壁纸和皮肤也不能塌。
  let wallStarted = false
  function mountWallpaper() {
    if (wallStarted) return
    if (!document.body) return
    wallStarted = true

    if (!document.getElementById('nx-wallpaper')) {
      const wall = document.createElement('div')
      wall.id = 'nx-wallpaper'
      wall.setAttribute('aria-hidden', 'true')
      document.body.insertBefore(wall, document.body.firstChild)

      const veil = document.createElement('div')
      veil.id = 'nx-wallpaper__veil'
      veil.setAttribute('aria-hidden', 'true')
      wall.after(veil)
    }
    // 内建壁纸默认用 ui/wallpaper.jpg，Rust 侧转成 data URL 给过来，
    // 不经过任何自建协议，天然避开 CSP。
    if (state.wall.image) {
      applyWallpaper()
    } else {
      invoke('wallpaper_data', { name: 'wallpaper.jpg' })
        .then((dataUrl) => {
          if (typeof dataUrl === 'string' && dataUrl.length > 100) {
            state.wall = Object.assign({}, state.wall, { image: dataUrl })
            applyWallpaper()
          }
        })
        .catch(() => {})
    }
    applyWallpaper()
  }

  // 壁纸配置来自 SkinSettings.wall（外壳 ui/wallpaper.jpg 或用户自选路径）
  function applyWallpaper() {
    const html = document.documentElement
    const w = state.wall || {}
    const on = w.enabled !== false && !!w.image
    html.setAttribute('data-nx-wall', on ? 'on' : 'off')
    if (w.image) {
      html.style.setProperty('--nx-wall-image', `url("${String(w.image).replace(/"/g, '\\"')}")`)
    } else {
      html.style.removeProperty('--nx-wall-image')
    }
    html.style.setProperty('--nx-wall-opacity', String(w.opacity ?? 1))
    html.style.setProperty('--nx-wall-blur', `${w.blur ?? 0}px`)
    html.style.setProperty('--nx-wall-veil', String(w.veil ?? 0.42))
    html.style.setProperty('--nx-wall-scale', String(w.scale ?? 1.06))
  }

  // ── 壳层挂载 ──────────────────────────────────────────────────────────────
  function mountShell() {
    document.body.setAttribute('data-nx-frameless', '')
    mountWallpaper()
    mountMirror()

    if (!document.getElementById('nexus-layout-fix')) {
      const fix = document.createElement('style')
      fix.id = 'nexus-layout-fix'
      fix.textContent = `
        html { --nx-titlebar-h: ${TITLEBAR_H}px; }
        html, body { height: 100% !important; }
        body { padding-top: var(--nx-titlebar-h) !important; box-sizing: border-box !important; }
        body > #root, body > #app { height: calc(100vh - var(--nx-titlebar-h)) !important; }
        /* 标题栏必须在任何页面元素之上，否则拖拽和按钮都会被 DSH 自己的层盖住 */
        .nx-titlebar { position: fixed !important; top: 0 !important; left: 0 !important;
          right: 0 !important; height: var(--nx-titlebar-h) !important;
          z-index: 2147483600 !important; pointer-events: auto !important; }
        .nx-titlebar * { pointer-events: auto; }
        .nx-titlebar .nx-dragfill { pointer-events: auto !important; }
        .nx-drawer, .nx-plugins, .nx-palette { z-index: 2147483500 !important; }
        /* 外壳三个浮层必须是 fixed 并脱离文档流，否则会被当成普通块撑高 body，
           整个页面多出一截滚动 —— 表现为「一进窗口要先往下滑才能看到聊天」。 */
        .nx-drawer, .nx-plugins, .nx-palette {
          position: fixed !important;
          top: var(--nx-titlebar-h) !important;
          bottom: 0 !important;
          right: 0 !important;
          left: auto !important;
          margin: 0 !important;
          max-height: none !important;
        }
        /* body 不许被任何东西撑出滚动条 */
        html, body { overflow: hidden !important; overscroll-behavior: none !important; }
        #nx-wallpaper, #nx-liquid-mirror { pointer-events: none !important; }
        #nx-wallpaper { height: 100vh !important; }
      `
      document.head.appendChild(fix)
    }

    if (!document.querySelector('.nx-titlebar')) {
      const bar = document.createElement('header')
      bar.className = 'nx-titlebar'
      bar.innerHTML = [
        '<div class="nx-brand">',
        '  <span class="nx-brand-mark"><i></i></span>',
        '  <span class="nx-brand-name">Nexus</span>',
        '  <span class="nx-kernel-dot" data-state="wait" title="内核状态"></span>',
        '</div>',
        '<div class="nx-dragfill"></div>',
        '<div class="nx-actions">',
        '  <button class="nx-act" data-act="palette" title="命令面板  Ctrl K">' + ICON.spark + '</button>',
        '  <button class="nx-act" data-act="drawer" title="外观设置  Ctrl ,">' + ICON.sliders + '</button>',
        '  <button class="nx-act" data-act="plugins" title="插件  Ctrl J">' + ICON.plug + '</button>',
        '</div>',
        '<div class="nx-winctl">',
        '  <button class="nx-win" data-win="minimize" title="最小化">' + ICON.min + '</button>',
        '  <button class="nx-win" data-win="maximize" title="最大化 / 还原">' + ICON.max + '</button>',
        '  <button class="nx-win nx-win-close" data-win="close" title="关闭">' + ICON.close + '</button>',
        '</div>',
      ].join('')
      document.body.appendChild(bar)
      wireDrag(bar)

      // 按钮用捕获阶段直接处理，避免被页面的事件拦截器吞掉
      bar.addEventListener(
        'click',
        (e) => {
          const act = e.target.closest('[data-act]')
          const win = e.target.closest('[data-win]')
          if (win) {
            e.preventDefault()
            e.stopPropagation()
            windowControls(win.dataset.win)
            return
          }
          if (act) {
            e.preventDefault()
            e.stopPropagation()
            if (act.dataset.act === 'palette') openPalette()
            else if (act.dataset.act === 'drawer') toggleDrawer()
            else if (act.dataset.act === 'plugins') togglePlugins()
          }
        },
        true,
      )
    }

    if (!document.querySelector('.nx-drawer')) buildDrawer()
    if (!document.querySelector('.nx-plugins')) buildPlugins()
    if (!document.querySelector('.nx-palette')) buildPalette()

    renderStatusBar()
    pollKernel()
    setInterval(pollKernel, 15000)
  }

  // ── 窗口 ──────────────────────────────────────────────────────────────────
  //
  // WebView2 模式：直接 call Tauri 的 window_control 命令。
  // Chromium 模式：窗口是 Rust 宿主进程建的，页面碰不到，只能通知外壳来做。
  //   这里走一个本地 HTTP 回调：外壳起的 ui-server 顺带暴露 /__nexus/win?action=，
  //   Rust 侧收到就在宿主窗口上执行对应操作。
  async function windowControls(kind) {
    try {
      if (window.__TAURI_INTERNALS__) {
        await invoke('window_control', { action: kind })
        return
      }
      const host = (window.__NEXUS__ && window.__NEXUS__.assetBase) || ''
      if (!host) return
      await fetch(host + '/__nexus/win?action=' + encodeURIComponent(kind), {
        cache: 'no-store',
      })
    } catch (e) {
      console.warn('[nexus] window', e)
    }
  }
  function toggleFullscreen() {
    windowControls('fullscreen')
  }

  // ── 设置抽屉 ──────────────────────────────────────────────────────────────
  function buildDrawer() {
    const d = document.createElement('aside')
    d.className = 'nx-drawer'
    d.innerHTML = [
      '<div class="nx-drawer-head">',
      '  <h3>外观 <span class="nx-count" data-skinname>aurora</span></h3>',
      '  <button class="nx-drawer-close" title="关闭">' + ICON.close + '</button>',
      '</div>',
      '<div class="nx-drawer-body"></div>',
    ].join('')
    document.body.appendChild(d)
    pinOverlay(d, 'right')
    d.querySelector('.nx-drawer-close').addEventListener('click', () => toggleDrawer(false))

    const body = d.querySelector('.nx-drawer-body')
    body.innerHTML = [
      '<section><h4>皮肤</h4><div class="nx-skin-grid">',
      SKINS.map(
        (s) =>
          '<button class="nx-skin-card" data-skin="' + s.id + '">' +
          '<span class="nx-skin-swatch" style="background:' + s.sw + '"></span>' +
          '<b>' + s.label + '</b><em>' + s.sub + '</em></button>'
      ).join(''),
      '</div></section>',

      '<section><h4>密度</h4><div class="nx-seg" data-seg="density">',
      DENSITIES.map((x) => '<button data-density="' + x.id + '">' + x.label + '</button>').join(''),
      '</div></section>',

      '<section><h4>圆角 <output data-out="radius"></output></h4>',
      '<input type="range" min="0" max="2" step="0.05" data-slider="radius" /></section>',

      '<section><h4>字号 <output data-out="font_scale"></output></h4>',
      '<input type="range" min="0.85" max="1.3" step="0.01" data-slider="font_scale" /></section>',

      '<section><h4>发光 <output data-out="glow"></output></h4>',
      '<input type="range" min="0" max="2" step="0.05" data-slider="glow" /></section>',

      '<section><h4>动效</h4><div class="nx-seg">',
      MOTIONS.map((x) => '<button data-motion="' + x.id + '">' + x.label + '</button>').join(''),
      '</div></section>',

      '<section><h4>字体</h4>',
      '<select data-select="font">',
      '<option value="">跟随 DSH 默认</option>',
      '<option value="&quot;JetBrains Mono&quot;,&quot;SF Mono&quot;,Consolas,monospace">JetBrains Mono（代码感）</option>',
      '<option value="&quot;HarmonyOS Sans SC&quot;,&quot;PingFang SC&quot;,&quot;Microsoft YaHei&quot;,sans-serif">HarmonyOS Sans SC</option>',
      '<option value="&quot;Segoe UI Variable&quot;,&quot;Segoe UI&quot;,&quot;Microsoft YaHei UI&quot;,sans-serif">Segoe UI Variable</option>',
      '<option value="&quot;MiSans&quot;,&quot;PingFang SC&quot;,&quot;Microsoft YaHei UI&quot;,sans-serif">MiSans</option>',
      '</select></section>',

      // ── 原来挤在窗口底部的那些东西，全部收进这里 ──
      '<section><h4>状态栏 <span class="nx-note">原本在窗口底部</span></h4>',
      '<label class="nx-switch"><input type="checkbox" data-flag="showStatusBar" /><span class="nx-switch-track"></span>',
      '<span class="nx-switch-text">显示底部状态栏<em>快捷键提示 · 内核在线状态 · 当前皮肤</em></span></label>',
      '</section>',

      '<section><h4>内核</h4>',
      '<div class="nx-kv" data-kernel-info><span>正在读取…</span></div>',
      '<div class="nx-actions-row" style="margin-top:10px">',
      '<button class="nx-btn" data-cmd="info">刷新状态</button>',
      '<button class="nx-btn" data-cmd="restart">重启内核</button>',
      '</div></section>',

      '<section><h4>快捷键</h4><div class="nx-keys">',
      '<div class="nx-key-row"><span><kbd>Ctrl</kbd><kbd>K</kbd></span><em>命令面板</em></div>',
      '<div class="nx-key-row"><span><kbd>Ctrl</kbd><kbd>,</kbd></span><em>外观设置</em></div>',
      '<div class="nx-key-row"><span><kbd>Ctrl</kbd><kbd>J</kbd></span><em>插件面板</em></div>',
      '<div class="nx-key-row"><span><kbd>F11</kbd></span><em>全屏</em></div>',
      '<div class="nx-key-row"><span><kbd>F12</kbd></span><em>开发者工具</em></div>',
      '</div></section>',

      '<section><h4>动作</h4><div class="nx-actions-row">',
      '<button class="nx-btn" data-cmd="reload">重载窗口</button>',
      '<button class="nx-btn" data-cmd="devtools">开发者工具</button>',
      '</div></section>',
    ].join('')

    body.addEventListener('click', (e) => {
      const pick = (sel) => e.target.closest(sel)
      const skin = pick('[data-skin]')
      const dens = pick('[data-density]')
      const mot = pick('[data-motion]')
      const cmd = pick('[data-cmd]')
      if (skin) patch({ skin: skin.dataset.skin })
      else if (dens) patch({ density: dens.dataset.density })
      else if (mot) patch({ motion: mot.dataset.motion })
      else if (cmd) runCmd(cmd.dataset.cmd)
    })
    body.addEventListener('input', (e) => {
      const sl = e.target.closest('[data-slider]')
      if (!sl) return
      const k = sl.dataset.slider
      const v = Number(sl.value)
      paintOut(k, v)
      applySkin({ [k]: v })
    })
    body.addEventListener('change', (e) => {
      const sl = e.target.closest('[data-slider]')
      const sel = e.target.closest('[data-select]')
      const flag = e.target.closest('[data-flag]')
      if (sl) patch({ [sl.dataset.slider]: Number(sl.value) })
      if (sel && sel.dataset.select === 'font') patch({ font: sel.value })
      if (flag && flag.dataset.flag === 'showStatusBar') toggleStatusBar(flag.checked)
    })
    syncDrawer()
  }

  function paintOut(k, v) {
    const out = document.querySelector('.nx-drawer-body [data-out="' + k + '"]')
    if (!out) return
    if (k === 'font_scale') out.textContent = Math.round(v * 100) + '%'
    else out.textContent = Number(v).toFixed(2) + '×'
  }

  function syncDrawer() {
    const body = document.querySelector('.nx-drawer-body')
    const nameEl = document.querySelector('[data-skinname]')
    if (nameEl) nameEl.textContent = state.skin
    if (!body) return
    const mark = (sel, attr, val) =>
      body.querySelectorAll(sel).forEach((b) => b.toggleAttribute('data-on', b.dataset[attr] === val))
    mark('[data-skin]', 'skin', state.skin)
    mark('[data-density]', 'density', state.density)
    mark('[data-motion]', 'motion', state.motion)
    body.querySelectorAll('[data-slider]').forEach((sl) => {
      const k = sl.dataset.slider
      if (document.activeElement !== sl) sl.value = String(state[k])
      paintOut(k, Number(state[k]))
    })
    const sel = body.querySelector('[data-select="font"]')
    if (sel && document.activeElement !== sel) sel.value = state.font || ''
    const sb = body.querySelector('[data-flag="showStatusBar"]')
    if (sb) sb.checked = state.showStatusBar !== false
    renderStatusBar()
  }

  // ── 底部状态栏（默认隐藏；开关在「外观 → 状态栏」） ──────────────────────
  function renderStatusBar() {
    let bar = document.querySelector('.nx-statusbar')
    const on = state.showStatusBar !== false
    if (!on) {
      if (bar) bar.remove()
      return
    }
    if (!bar) {
      bar = document.createElement('footer')
      bar.className = 'nx-statusbar nx-no-drag'
      bar.innerHTML = [
        '<span class="nx-sb-item" data-sb="kernel"><i class="nx-kernel-dot" data-state="wait"></i><em>内核</em></span>',
        '<span class="nx-sb-sep"></span>',
        '<span class="nx-sb-item" data-sb="skin"><em>外观</em></span>',
        '<span class="nx-sb-spacer"></span>',
        '<span class="nx-sb-hint"><kbd>Ctrl</kbd><kbd>K</kbd> 命令</span>',
        '<span class="nx-sb-hint"><kbd>Ctrl</kbd><kbd>,</kbd> 外观</span>',
        '<span class="nx-sb-hint"><kbd>Ctrl</kbd><kbd>J</kbd> 插件</span>',
      ].join('')
      bar.addEventListener('click', (e) => {
        const item = e.target.closest('[data-sb]')
        if (item && item.dataset.sb === 'skin') toggleDrawer(true)
        if (item && item.dataset.sb === 'kernel') showKernelInfo()
      })
      document.body.appendChild(bar)
      document.documentElement.setAttribute('data-nx-statusbar', '')
    }
    const skinEl = bar.querySelector('[data-sb="skin"] em')
    if (skinEl) skinEl.textContent = state.skin
    pollKernel()
  }

  function toggleStatusBar(on) {
    state.showStatusBar = !!on
    renderStatusBar()
  }

  async function refreshKernelInfo() {
    const box = document.querySelector('[data-kernel-info]')
    if (!box) return
    try {
      const [env, health] = await Promise.all([invoke('nexus_env'), invoke('kernel_health')])
      const k = (env && env.kernel) || {}
      const v = (env && env.versions) || {}
      const okHtml = health && health.ok
        ? '<b style="color:#34d39b">在线</b> · HTTP ' + health.status + (health.authenticated ? ' · 已认证' : '')
        : '<b style="color:#ff6b6b">不可达</b>'
      box.innerHTML = [
        '<div><span>地址</span><em>' + (k.url ? k.url.replace(/token=.*$/, 'token=•••') : '（未启动）') + '</em></div>',
        '<div><span>进程</span><em>PID ' + (k.pid || '-') + ' · 端口 ' + (k.port || '-') + (k.reused ? ' · 复用' : '') + '</em></div>',
        '<div><span>健康</span><em>' + okHtml + '</em></div>',
        '<div><span>外壳</span><em>Rust ' + (v.rust || '?') + ' · ' + (v.webview || 'WebView2') + '</em></div>',
      ].join('')
    } catch (e) {
      box.innerHTML = '<span>读取失败：' + e + '</span>'
    }
  }

  // 外壳浮层统一钉死：不依赖 CSS 层叠，直接写内联样式。
  // 原因：这些浮层一旦被算成 static/relative，就会作为普通块流进 body，
  // 把文档撑高（实测撑到 2524px），表现为「一进窗口要先往下滑才能看到聊天」。
  function pinOverlay(el, side) {
    const s = el.style
    s.setProperty('position', 'fixed', 'important')
    s.setProperty('top', TITLEBAR_H + 'px', 'important')
    s.setProperty('bottom', '0', 'important')
    s.setProperty('height', 'auto', 'important')
    s.setProperty('max-height', 'none', 'important')
    s.setProperty('margin', '0', 'important')
    s.setProperty('float', 'none', 'important')
    if (side === 'right') {
      s.setProperty('right', '0', 'important')
      s.setProperty('left', 'auto', 'important')
    } else {
      s.setProperty('left', '0', 'important')
      s.setProperty('right', 'auto', 'important')
    }
    // 入场动画靠 translateX(±100%) 实现，但一旦 position 被强制成 fixed，
    // 位移方向会和实际停靠边冲突，所以这里改成「只在关闭时位移」。
    // 打开状态由 syncOverlay() 负责清掉 transform。
    syncOverlay(el, side)
  }

  /** 按 data-open 状态同步 transform / opacity / pointer-events（内联，压过任何样式表）。
   *  注意：这里不能用 !important —— `transform: none !important` 与过渡动画的
   *  插值冲突，浏览器会把它判成无效值并回退到样式表里的 translateX(100%)。 */
  function syncOverlay(el, side) {
    const s = el.style
    const open = el.hasAttribute('data-open')
    if (open) {
      s.transform = 'none'
      s.opacity = '1'
      s.pointerEvents = 'auto'
    } else {
      const dir = side === 'right' ? '100%' : '-100%'
      s.transform = 'translateX(' + dir + ')'
      s.opacity = '0'
      s.pointerEvents = 'none'
    }
  }

  function toggleDrawer(force) {
    const d = document.querySelector('.nx-drawer')
    if (!d) return
    pinOverlay(d, 'right')
    const on = force === undefined ? !d.hasAttribute('data-open') : force
    d.toggleAttribute('data-open', on)
    syncOverlay(d, 'right')
  }

  // ── 插件面板 ──────────────────────────────────────────────────────────────
  async function buildPlugins() {
    const p = document.createElement('aside')
    p.className = 'nx-plugins'
    p.innerHTML = [
      '<div class="nx-drawer-head">',
      '  <h3>插件 <span class="nx-count" data-count>·</span></h3>',
      '  <button class="nx-drawer-close" title="关闭">' + ICON.close + '</button>',
      '</div>',
      '<div class="nx-plugin-search"><input placeholder="过滤  @deepseek-ai/…" spellcheck="false" /></div>',
      '<div class="nx-plugin-list" data-list><div class="nx-plugin-empty">正在读取…</div></div>',
    ].join('')
    document.body.appendChild(p)
    pinOverlay(p, 'left')
    p.querySelector('.nx-drawer-close').addEventListener('click', () => togglePlugins(false))

    const listEl = p.querySelector('[data-list]')
    const countEl = p.querySelector('[data-count]')
    const input = p.querySelector('input')
    let all = []

    const renderList = (q) => {
      const items = all.filter((x) => !q || (x.name + ' ' + (x.version || '')).toLowerCase().includes(q))
      if (!items.length) {
        listEl.innerHTML = '<div class="nx-plugin-empty">没有匹配的插件</div>'
        return
      }
      listEl.innerHTML = items
        .map(
          (x) =>
            '<div class="nx-plugin-row" title="' + (x.path || '') + '">' +
            '<span class="nx-plugin-kind" data-kind="' + (x.kind || 'pkg') + '"></span>' +
            '<div class="nx-plugin-meta"><b>' +
            x.name.replace(/^@deepseek-ai\//, '') +
            '</b><em>' +
            (x.version || x.kind || '') +
            '</em></div>' +
            // 只有带目录路径的插件才能"复制成副本"（装进当前 profile 的 node_modules）
            (x.path
              ? '<button class="nx-plugin-copy" data-path="' +
                String(x.path).replace(/"/g, '&quot;') +
                '" title="复制一份到本机插件目录，之后可自由改动">副本</button>'
              : '') +
            '</div>'
        )
        .join('')
    }

    // 「副本」按钮：把插件源码复制到 <root>/plugins/<name>，之后可以在那儿改。
    listEl.addEventListener('click', async (e) => {
      const btn = e.target.closest('.nx-plugin-copy')
      if (!btn) return
      const path = btn.dataset.path
      if (!path) return
      const old = btn.textContent
      btn.textContent = '…'
      btn.disabled = true
      try {
        const where = await invoke('install_plugin_copy', { path })
        btn.textContent = '已复制'
        toast('已复制到 ' + where)
        setTimeout(() => {
          btn.textContent = old
          btn.disabled = false
        }, 2200)
      } catch (err) {
        btn.textContent = '失败'
        toast('复制失败：' + err)
        setTimeout(() => {
          btn.textContent = old
          btn.disabled = false
        }, 2600)
      }
    })

    try {
      const res = await invoke('list_plugins')
      all = (res && res.items) || []
      countEl.textContent = String(all.length)
      renderList('')
    } catch (e) {
      listEl.innerHTML = '<div class="nx-plugin-empty">读取失败：' + e + '</div>'
    }
    input.addEventListener('input', () => renderList(input.value.trim().toLowerCase()))
  }

  function togglePlugins(force) {
    const p = document.querySelector('.nx-plugins')
    if (!p) return
    pinOverlay(p, 'left')
    const on = force === undefined ? !p.hasAttribute('data-open') : force
    p.toggleAttribute('data-open', on)
    syncOverlay(p, 'left')
  }

  // ── 命令面板 ──────────────────────────────────────────────────────────────
  let paletteApi = null

  function buildPalette() {
    const palette = document.createElement('div')
    palette.className = 'nx-palette'
    palette.innerHTML = [
      '<div class="nx-palette-panel" role="dialog" aria-label="命令面板">',
      '  <div class="nx-palette-head">',
      '    <span class="nx-palette-kicker">NEXUS</span>',
      '    <input class="nx-palette-input" placeholder="搜索命令 · 皮肤 / 布局 / 面板 / 内核" spellcheck="false" />',
      '  </div>',
      '  <ul class="nx-palette-list"></ul>',
      '  <footer class="nx-palette-foot"><kbd>↑</kbd><kbd>↓</kbd><span>选择</span><kbd>↵</kbd><span>执行</span><kbd>Esc</kbd><span>关闭</span></footer>',
      '</div>',
    ].join('')
    document.body.appendChild(palette)
    palette.style.setProperty('position', 'fixed', 'important')
    palette.style.setProperty('inset', '0', 'important')
    palette.style.setProperty('z-index', '2147483600', 'important')

    const input = palette.querySelector('.nx-palette-input')
    const list = palette.querySelector('.nx-palette-list')
    let items = []
    let cursor = 0

    const catalog = () => {
      const out = []
      SKINS.forEach((s) => out.push({ g: '皮肤', label: s.label + ' · ' + s.sub, icon: ICON.spark, run: () => patch({ skin: s.id }) }))
      DENSITIES.forEach((d) => out.push({ g: '布局', label: '密度 · ' + d.label, icon: ICON.sliders, run: () => patch({ density: d.id }) }))
      ;[0.6, 0.8, 1, 1.3, 1.6].forEach((r) => out.push({ g: '布局', label: '圆角 · ' + r.toFixed(2) + '×', icon: ICON.sliders, run: () => patch({ radius: r }) }))
      ;[0.9, 1, 1.1, 1.25].forEach((f) => out.push({ g: '布局', label: '字号 · ' + Math.round(f * 100) + '%', icon: ICON.sliders, run: () => patch({ font_scale: f }) }))
      MOTIONS.forEach((m) => out.push({ g: '动效', label: '动效 · ' + m.label, icon: ICON.sliders, run: () => patch({ motion: m.id }) }))
      out.push(
        { g: '面板', label: '外观设置', icon: ICON.sliders, run: () => toggleDrawer(true) },
        { g: '面板', label: '插件面板', icon: ICON.plug, run: () => togglePlugins(true) },
        { g: '内核', label: '内核状态', icon: ICON.terminal, run: showKernelInfo },
        { g: '内核', label: '重启内核', icon: ICON.terminal, run: () => runCmd('restart') },
        { g: '内核', label: '重载窗口', icon: ICON.globe, run: () => location.reload() },
        { g: '内核', label: '开发者工具', icon: ICON.gear, run: () => invoke('toggle_devtools').catch(() => {}) },
        { g: '窗口', label: '全屏切换', icon: ICON.layers || ICON.max, run: toggleFullscreen },
        { g: '窗口', label: '最小化', icon: ICON.min, run: () => windowControls('minimize') },
        { g: '窗口', label: '关闭 Nexus', icon: ICON.close, run: () => windowControls('close') }
      )
      return out
    }

    const render = () => {
      list.innerHTML = items
        .map(
          (c, i) =>
            '<li class="nx-cmd" data-i="' + i + '"' + (i === cursor ? ' data-sel' : '') + '>' +
            '<span class="nx-cmd-icon">' + (c.icon || ICON.gear) + '</span>' +
            '<span class="nx-cmd-label">' + c.label + '</span>' +
            '<span class="nx-cmd-group">' + (c.g || '') + '</span></li>'
        )
        .join('')
      const sel = list.querySelector('[data-sel]')
      if (sel) sel.scrollIntoView({ block: 'nearest' })
    }

    const filter = () => {
      const q = input.value.trim().toLowerCase()
      items = catalog().filter((c) => !q || (c.g + c.label).toLowerCase().includes(q))
      cursor = 0
      render()
    }

    const open = () => {
      filter()
      palette.setAttribute('data-open', '')
      input.value = ''
      filter()
      setTimeout(() => input.focus(), 30)
    }
    const close = () => palette.removeAttribute('data-open')

    function run(i) {
      const c = items[i]
      close()
      if (c) Promise.resolve(c.run()).catch((e) => console.warn('[nexus] cmd', e))
    }

    input.addEventListener('input', filter)
    list.addEventListener('mousemove', (e) => {
      const el = e.target.closest('.nx-cmd')
      if (el && Number(el.dataset.i) !== cursor) {
        cursor = Number(el.dataset.i)
        render()
      }
    })
    list.addEventListener('click', (e) => {
      const el = e.target.closest('.nx-cmd')
      if (el) run(Number(el.dataset.i))
    })
    palette.addEventListener('mousedown', (e) => {
      if (e.target === palette) close()
    })
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        close()
      } else if (e.key === 'ArrowDown') {
        e.preventDefault()
        cursor = Math.min(cursor + 1, items.length - 1)
        render()
      } else if (e.key === 'ArrowUp') {
        e.preventDefault()
        cursor = Math.max(cursor - 1, 0)
        render()
      } else if (e.key === 'Enter') {
        e.preventDefault()
        run(cursor)
      }
    })

    paletteApi = { open, close }
  }

  function openPalette() {
    if (paletteApi) paletteApi.open()
  }

  // ── 设置持久化 ────────────────────────────────────────────────────────────
  async function patch(p) {
    applySkin(p)
    try {
      const next = await invoke('apply_settings', { patch: p })
      if (next) applySkin(next)
    } catch (e) {
      toast('设置保存失败：' + e)
    }
  }

  async function runCmd(kind) {
    try {
      if (kind === 'reload') location.reload()
      else if (kind === 'devtools') await invoke('toggle_devtools')
      else if (kind === 'info') await showKernelInfo()
      else if (kind === 'restart') {
        toast('正在重启内核…', 6000)
        const url = await invoke('restart_kernel')
        toast('内核已重启，正在重新载入…', 3000)
        setTimeout(() => {
          location.href = url
        }, 700)
      }
    } catch (e) {
      toast('操作失败：' + e, 4000)
    }
  }

  async function showKernelInfo() {
    toggleDrawer(true)
    await refreshKernelInfo()
  }

  // ── Toast ─────────────────────────────────────────────────────────────────
  let toastTimer = null
  function toast(text, ms) {
    let el = document.querySelector('.nx-toast')
    if (!el) {
      el = document.createElement('div')
      el.className = 'nx-toast'
      document.body.appendChild(el)
    }
    el.textContent = text
    el.setAttribute('data-show', '')
    clearTimeout(toastTimer)
    toastTimer = setTimeout(() => el.removeAttribute('data-show'), ms || 2600)
  }

  async function pollKernel() {
    const dots = document.querySelectorAll('.nx-kernel-dot')
    if (!dots.length) return
    let h = null
    try {
      h = await invoke('kernel_health')
    } catch (_) {}
    const st = h && h.ok ? (h.authenticated ? 'ok' : 'auth') : 'down'
    dots.forEach((dot) => {
      dot.dataset.state = st
      dot.title = h && h.ok ? '内核在线 · HTTP ' + h.status : '内核不可达'
    })
  }

  // ── 快捷键（捕获阶段，先于 DSH 处理） ────────────────────────────────────
  window.addEventListener(
    'keydown',
    (e) => {
      if (e.key === 'F11') {
        e.preventDefault()
        e.stopPropagation()
        toggleFullscreen()
        return
      }
      const mod = e.ctrlKey || e.metaKey
      if (!mod) return
      const k = e.key.toLowerCase()
      if (k === 'k' && !e.shiftKey) {
        e.preventDefault()
        e.stopPropagation()
        openPalette()
      } else if (k === ',' || e.key === ',') {
        e.preventDefault()
        e.stopPropagation()
        toggleDrawer()
      } else if (k === 'j' && !e.shiftKey) {
        e.preventDefault()
        e.stopPropagation()
        togglePlugins()
      } else if (e.key === 'F12' || (e.shiftKey && k === 'i')) {
        e.preventDefault()
        e.stopPropagation()
        invoke('toggle_devtools').catch(() => {})
      }
    },
    true
  )

  // ── 启动 ──────────────────────────────────────────────────────────────────
  function boot() {
    ensureDom(() => {
      loadCss().then(async () => {
        try {
          const env = await invoke('nexus_env')
          if (env && env.settings) applySkin(env.settings)
        } catch (e) {
          console.warn('[nexus] env', e)
        }
        mountShell()
        window.__NX_READY__ = true
      })
    })
  }

  window.Nexus = {
    version: '0.3.0-rust',
    state: () => state,
    patch,
    toast,
    toggleDrawer,
    togglePlugins,
    openPalette,
    reloadCss: () => {
      const el = document.getElementById('nexus-skin')
      if (el) el.remove()
      loadCss()
    },
  }

  boot()
})()
