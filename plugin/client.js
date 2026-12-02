// Generated from ui/appearance.client.js — 供 dsh-client-modules 以 /plugins/<id>/client.js 加载。
(() => {
  if (!window.__ModuleLoader__) return;
  window.__ModuleLoader__.load({
    id: 'dsh-nexus-appearance',
    factory: (require) => {
      'use strict';
  // 皮肤 / 液态玻璃 / 壁纸 / 镜像高光现在全部由外壳注入（ui/skin.css +
  // ui/wallpaper.css，见 src-tauri/src/inject.js）。插件只负责「外观」设置面板
  // ——用户把这个插件关掉，外观基线照样在，不会塌。
  //
  // ⚠️ bootRefractFilter 必须放在 apply 里，不能放在 factory 体顶部。
  // factory 体内任何 DOM 副作用都会让模块提前物化，此时 client-modules 的
  // platform seed 还没把 shell 的 React 实例登记进来，require('react') 拿到
  // 的是另一个副本 → 组件里 useState 直接报 React error #321 (Invalid hook call)。
  // dsh-video-skin 能正常工作，正是因为它 factory 体里只有 var React = require('react')。

  function bootRefractFilter() {
    try {
      if (document.getElementById('nx-refract-svg')) return;
      var NS_SVG = 'http://www.w3.org/2000/svg';
      var svg = document.createElementNS(NS_SVG, 'svg');
      svg.setAttribute('id', 'nx-refract-svg');
      svg.setAttribute('width', '0');
      svg.setAttribute('height', '0');
      svg.setAttribute('aria-hidden', 'true');
      svg.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none';
      svg.innerHTML =
        '<filter id="nx-refract" x="-20%" y="-20%" width="140%" height="140%" ' +
        'color-interpolation-filters="sRGB">' +
        '<feTurbulence type="fractalNoise" baseFrequency="0.008 0.012" numOctaves="2" ' +
        'seed="7" result="noise"/>' +
        '<feGaussianBlur in="noise" stdDeviation="6" result="soft"/>' +
        '<feDisplacementMap in="SourceGraphic" in2="soft" scale="14" ' +
        'xChannelSelector="R" yChannelSelector="G" result="warped"/>' +
        '</filter>';
      (document.body || document.documentElement).appendChild(svg);
    } catch (e) { /* 滤镜是增强项 */ }
  }

  var log = function () {
    try { console.log.apply(console, ['[nexus/appearance]'].concat([].slice.call(arguments))); } catch (e) {}
  };

  // ── 宿主桥 ────────────────────────────────────────────────────────────────

  function tauriInvoke(cmd, args) {
    var g = globalThis;
    var internals = g.__TAURI_INTERNALS__;
    if (!internals || typeof internals.invoke !== 'function') return null;
    try {
      return Promise.resolve(internals.invoke(cmd, args || {}));
    } catch (e) {
      return Promise.reject(e);
    }
  }

  var FALLBACK_KEY = 'nexus.appearance.v1';

  var DEFAULT_SETTINGS = {
    skin: 'aurora',
    density: 'comfortable',
    radius: 1,
    fontScale: 1,
    glow: 1,
    motion: 'full',
    font: '',
    material: 'liquid',
    showStatusBar: false,
    engine: 'webview2',
  };

  function readLocal() {
    try {
      var raw = localStorage.getItem(FALLBACK_KEY);
      if (!raw) return null;
      var parsed = JSON.parse(raw);
      return parsed && typeof parsed === 'object' ? parsed : null;
    } catch (e) {
      return null;
    }
  }

  function writeLocal(patch) {
    try {
      var next = Object.assign({}, readLocal() || {}, patch);
      localStorage.setItem(FALLBACK_KEY, JSON.stringify(next));
      return next;
    } catch (e) {
      return patch;
    }
  }

  var settings = Object.assign({}, DEFAULT_SETTINGS, readLocal() || {});

  function patchSettings(patch) {
    Object.keys(patch).forEach(function (k) { settings[k] = patch[k]; });
    writeLocal(patch);
    var p = tauriInvoke('apply_settings', { patch: patch });
    if (p) p.then(function (next) { if (next) { Object.assign(settings, next); applyToDom(); } }).catch(function () {});
    applyToDom();
  }

  function refreshSettings() {
    var p = tauriInvoke('nexus_env', {});
    if (!p) return;
    p.then(function (env) {
      if (env && env.settings) {
        // 外壳存的是权威值（它才知道窗口材质到底套没套上），
        // 但不能用它覆盖用户刚在本机调好、还没回写的项。
        Object.keys(env.settings).forEach(function (k) {
          if (env.settings[k] !== undefined && env.settings[k] !== null && env.settings[k] !== '') {
            settings[k] = env.settings[k];
          }
        });
        persistLocal(settings);
        applyToDom();
      }
    }).catch(function () {});
    // 顺带把可用壁纸名单拉回来，设置面板的「选择图片」要用
    var w = tauriInvoke('wallpaper_url', {});
    if (w) {
      w.then(function (list) {
        if (Array.isArray(list)) globalThis.__NEXUS_WALLPAPERS__ = list;
      }).catch(function () {});
    }
  }

  // 把当前内存里的设置整份写回 localStorage，保证下次启动的第一帧就对。
  function persistLocal(s) {
    try {
      var keys = Object.keys(DEFAULT_SETTINGS);
      var out = {};
      keys.forEach(function (k) { if (s[k] !== undefined) out[k] = s[k]; });
      localStorage.setItem(FALLBACK_KEY, JSON.stringify(out));
    } catch (e) {}
  }

  function kernelHealth() {
    var p = tauriInvoke('kernel_health', {});
    return p || Promise.resolve({ ok: false, reason: 'no-host' });
  }

  // ── DOM 应用 ──────────────────────────────────────────────────────────────

  var SKINS = [
    { id: 'aurora',   name: 'Aurora 冷蓝紫',   hint: '冷调渐变，默认' },
    { id: 'graphite', name: 'Graphite 纯灰',   hint: '中性无彩，最耐看' },
    { id: 'ember',    name: 'Ember 暖橙',      hint: '暖光，夜里护眼' },
    { id: 'jade',     name: 'Jade 护眼绿',     hint: '低饱和青绿' },
    { id: 'daylight', name: 'Daylight 浅色纸感', hint: '亮色皮肤' },
    { id: 'obsidian', name: 'Obsidian 纯黑 OLED', hint: '纯黑省电' },
    { id: 'sakura',   name: 'Sakura 樱粉',     hint: '柔和粉紫' },
  ];

  var DENSITIES = [
    { id: 'compact', name: '紧凑' },
    { id: 'comfortable', name: '标准' },
    { id: 'spacious', name: '宽松' },
  ];

  var MOTIONS = [
    { id: 'full', name: '完整' },
    { id: 'lite', name: '精简' },
    { id: 'off', name: '关闭' },
  ];

  var MATERIALS = [
    { id: 'liquid', name: '液态玻璃（实时折射）' },
    { id: 'mica', name: 'Mica' },
    { id: 'acrylic', name: 'Acrylic' },
    { id: 'none', name: '无' },
  ];

  // 渲染内核。webview2 = 原生、轻、快（默认）；chromium = 真 Chromium（可嵌入、可自定）。
  var ENGINES = [
    { id: 'webview2', name: 'WebView2（原生，默认）' },
    { id: 'chromium', name: 'Chromium（内嵌完整内核）' },
  ];

  var FONTS = [
    { id: '', name: '跟随 DSH 默认' },
    { id: "'JetBrains Mono','Cascadia Code',Consolas,monospace", name: 'JetBrains Mono' },
    { id: "'HarmonyOS Sans SC','PingFang SC',sans-serif", name: 'HarmonyOS Sans SC' },
    { id: "'Segoe UI Variable Text','Segoe UI',sans-serif", name: 'Segoe UI Variable' },
    { id: "'MiSans','PingFang SC',sans-serif", name: 'MiSans' },
    { id: "'Microsoft YaHei UI','Microsoft YaHei',sans-serif", name: '微软雅黑 UI' },
  ];

  // 真正生效的快捷键：修饰键用 + 连接，渲染时按 + 切成独立键帽。
  var SHORTCUTS = [
    ['Ctrl+K', '命令面板'],
    ['Ctrl+,', '打开外观设置'],
    ['Ctrl+J', '插件面板'],
    ['F11', '全屏'],
    ['F12', '开发者工具'],
    ['Ctrl+Shift+K', '换下一套皮肤'],
  ];

  // 把 'Ctrl+Shift+K' 渲染成一串键帽，而不是一整段乱码文本。
  function kbd(combo) {
    var parts = String(combo).split('+');
    var out = [];
    for (var i = 0; i < parts.length; i++) {
      var p = parts[i];
      // 组合键末尾的空串代表字面加号（如 Ctrl++）
      if (p === '') p = '+';
      out.push(h('kbd', { className: 'nxap-kbd', key: i }, p));
      if (i < parts.length - 1) out.push(h('span', { className: 'nxap-kbd-plus', key: 'p' + i }, '+'));
    }
    return h('span', { className: 'nxap-kbd-group' }, out);
  }

  function applyToDom() {
    try {
      var root = document.documentElement;
      root.setAttribute('data-nx-skin', settings.skin || 'aurora');
      root.setAttribute('data-nx-density', settings.density || 'comfortable');
      root.setAttribute('data-nx-motion', settings.motion || 'full');
      root.setAttribute('data-nx-material', settings.material || 'liquid');
      root.style.setProperty('--nx-radius-scale', String(settings.radius == null ? 1 : settings.radius));
      root.style.setProperty('--nx-font-scale', String(settings.fontScale == null ? 1 : settings.fontScale));
      root.style.setProperty('--nx-glow', String(settings.glow == null ? 1 : settings.glow));
      if (settings.font) {
        root.style.setProperty('--dsh-font-family-text', settings.font);
        root.style.setProperty('--dsw-font-family', settings.font);
      } else {
        root.style.removeProperty('--dsh-font-family-text');
        root.style.removeProperty('--dsw-font-family');
      }
      // 材质切换要通知 Rust 侧（mica/acrylic 走 DWM、liquid 走 CSS 折射层）
      if (settings.material) {
        var p = tauriInvoke('set_material', { material: settings.material });
        if (p) p.then(function (mode) {
          root.setAttribute('data-nx-material-mode', String(mode || '').split(':')[1] || 'css');
        }).catch(function () {
          root.setAttribute('data-nx-material-mode', 'css');
        });
      }
      // 液态玻璃：启动鼠标跟随的实时镜面高光
      if ((settings.material || 'liquid') === 'liquid') {
        ensureMirrorHighlight();
      }
    } catch (e) { /* ignore */ }
  }

  // ── 极简 CSS 作用域（不依赖构建期 CSS Modules）──────────────────────────────

  var STYLE_ID = 'nexus-appearance-style';
  var CSS_TEXT = [
    '.nxap-wrap{display:flex;flex-direction:column;gap:26px;width:100%;padding:2px 0 28px}',
    '.nxap-sec{display:flex;flex-direction:column;gap:12px}',
    '.nxap-title{font-size:13px;font-weight:600;letter-spacing:.02em;color:var(--dsw-alias-label-primary,#e8eaed);margin:0}',
    '.nxap-desc{font-size:12px;line-height:1.6;color:var(--dsw-alias-label-tertiary,#8b909a);margin:0}',
    '.nxap-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(148px,1fr));gap:10px}',
    '.nxap-card{position:relative;display:flex;flex-direction:column;gap:8px;padding:10px;border-radius:12px;cursor:pointer;',
    'border:1px solid var(--dsw-alias-border-l4,rgba(255,255,255,.1));background:var(--dsw-alias-settings-card-fill,rgba(255,255,255,.03));',
    'transition:border-color .18s ease,transform .18s ease,box-shadow .18s ease}',
    '.nxap-card:hover{transform:translateY(-1px);border-color:var(--dsw-alias-border-l2,rgba(255,255,255,.2))}',
    '.nxap-card[data-on="1"]{border-color:var(--nx-accent,#5b8cff);box-shadow:0 0 0 1px var(--nx-accent,#5b8cff) inset}',
    '.nxap-sw{height:44px;border-radius:8px;position:relative;overflow:hidden}',
    '.nxap-card-name{font-size:12px;font-weight:600;color:var(--dsw-alias-label-primary,#e8eaed)}',
    '.nxap-card-hint{font-size:11px;color:var(--dsw-alias-label-tertiary,#8b909a);line-height:1.4}',
    '.nxap-seg{display:inline-flex;flex-wrap:wrap;padding:3px;gap:3px;border-radius:10px;background:var(--dsw-alias-bg-layer-2,rgba(255,255,255,.05));max-width:100%}',
    '.nxap-seg button{appearance:none;border:0;background:transparent;cursor:pointer;font:inherit;font-size:12px;padding:6px 11px;border-radius:7px;color:var(--dsw-alias-label-tertiary,#8b909a);white-space:nowrap}',
    '.nxap-seg button[data-on="1"]{background:var(--dsw-alias-bg-layer-3,rgba(255,255,255,.12));color:var(--dsw-alias-label-primary,#fff)}',
    '.nxap-row{display:flex;align-items:center;justify-content:space-between;gap:16px;padding:10px 0;flex-wrap:wrap}',
    '.nxap-field{display:flex;flex-direction:column;gap:6px;flex:1 1 260px;min-width:0}',
    '.nxap-field label{font-size:11px;color:var(--dsw-alias-label-tertiary,#8b909a)}',
    '.nxap-row-label{font-size:12px;color:var(--dsw-alias-label-primary,#e8eaed)}',
    '.nxap-row-value{font-size:11px;color:var(--dsw-alias-label-tertiary,#8b909a);min-width:44px;text-align:right;font-variant-numeric:tabular-nums}',
    '.nxap-range{-webkit-appearance:none;appearance:none;width:100%;height:22px;background:transparent;cursor:pointer}',
    '.nxap-range::-webkit-slider-runnable-track{height:4px;border-radius:2px;background:var(--dsw-alias-bg-layer-3,rgba(255,255,255,.14))}',
    '.nxap-range::-webkit-slider-thumb{-webkit-appearance:none;width:14px;height:14px;margin-top:-5px;border-radius:50%;background:var(--nx-accent,#5b8cff);border:2px solid var(--dsw-alias-bg-base,#17181c)}',
    '.nxap-select{appearance:none;border:1px solid var(--dsw-alias-border-l4,rgba(255,255,255,.12));background:var(--dsw-alias-bg-layer-2,rgba(255,255,255,.05));',
    'color:var(--dsw-alias-label-primary,#e8eaed);font:inherit;font-size:12px;padding:7px 30px 7px 10px;border-radius:8px;cursor:pointer;min-width:200px}',
    '.nxap-table{display:flex;flex-direction:column;gap:8px}',
    '.nxap-kv{display:flex;align-items:center;gap:10px;font-size:12px;color:var(--dsw-alias-label-secondary,#b7bcc6)}',
    '.nxap-kv b{font-weight:600;color:var(--dsw-alias-label-primary,#e8eaed);min-width:64px}',
    '.nxap-code{font-family:var(--ds-font-family-code,Consolas,monospace);font-size:11.5px;color:var(--dsw-alias-label-secondary,#b7bcc6);',
    'background:var(--dsw-alias-bg-layer-2,rgba(255,255,255,.05));border-radius:6px;padding:4px 8px;word-break:break-all}',
    '.nxap-kbd{display:inline-block;font-family:var(--ds-font-family-code,Consolas,monospace);font-size:11px;min-width:22px;text-align:center;',
    'padding:3px 6px;border-radius:6px;border:1px solid var(--dsw-alias-border-l4,rgba(255,255,255,.14));background:var(--dsw-alias-bg-layer-2,rgba(255,255,255,.05))}',
    '.nxap-kbd-group{display:inline-flex;align-items:center;gap:3px;min-width:88px}',
    '.nxap-kbd-plus{font-size:10px;color:var(--dsw-alias-label-tertiary,#8b909a);line-height:1}',
    '.nxap-actions{display:flex;flex-wrap:wrap;gap:8px}',
    '.nxap-btn{appearance:none;border:1px solid var(--dsw-alias-border-l4,rgba(255,255,255,.14));background:var(--dsw-alias-bg-layer-2,rgba(255,255,255,.05));',
    'color:var(--dsw-alias-label-primary,#e8eaed);font:inherit;font-size:12px;padding:7px 14px;border-radius:8px;cursor:pointer;transition:background .16s}',
    '.nxap-btn:hover{background:var(--dsw-alias-bg-layer-3,rgba(255,255,255,.12))}',
    '.nxap-btn[data-tone="primary"]{background:var(--nx-accent,#5b8cff);border-color:transparent;color:#fff}',
    '.nxap-dot{width:7px;height:7px;border-radius:50%;background:#8b909a;flex:0 0 auto}',
    '.nxap-dot[data-state="ok"]{background:#35c46a;box-shadow:0 0 0 3px rgba(53,196,106,.16)}',
    '.nxap-dot[data-state="auth"]{background:#f0a020}',
    '.nxap-dot[data-state="down"]{background:#e5484d}',
    '.nxap-hr{height:1px;background:var(--dsw-alias-border-l4,rgba(255,255,255,.08));border:0;margin:2px 0}',
  ].join('');

  function ensureStyle() {
    if (document.getElementById(STYLE_ID)) return;
    var el = document.createElement('style');
    el.id = STYLE_ID;
    el.textContent = CSS_TEXT;
    document.head.appendChild(el);
  }

  // ── 液态玻璃 · 实时镜面高光（苹果 Liquid Glass 那种「活着」的折射）───────────
  // 一个 requestAnimationFrame 驱动的全屏高光层：鼠标移到哪，镜面光斑就跟到哪，
  // 相当于玻璃表面实时计算入射光的镜面反射方向。仅在 material=liquid 时启用，
  // motion=off 或 prefers-reduced-motion 时自动停用，绝不抢帧、不卡输入。
  var mirrorMounted = false;
  var mirrorPending = false;

  // ── 液态玻璃 · 实时镜面高光 ────────────────────────────────────────────
  // 这一层已经搬到外壳（src-tauri/src/inject.js 的 mountMirror +
  // ui/wallpaper.css 的 #nx-liquid-mirror 规则）。插件不再自己建，否则
  // 页面上会出现两份高光叠在一起。这里只保留空实现，保持原有调用点不炸。
  var mirrorMounted = true;
  var mirrorPending = false;

  function ensureMirrorHighlight() {
    // 由外壳负责；此处 intentionally 留空。
  }

  function mirrorReveal() {
    // 同上。
  }

  // 材质是 liquid 且动效没关时才显形；切换材质走这里。
  function mirrorReveal() {
    var host = document.getElementById('nx-liquid-mirror');
    if (!host) return;
    var mat = document.documentElement.getAttribute('data-nx-material');
    var motion = document.documentElement.getAttribute('data-nx-motion');
    host.style.visibility = mat === 'liquid' && motion !== 'off' ? 'visible' : 'hidden';
  }

  // ── React 占位（loader 会提供真 React，这里用它的 createElement）──────────

  var React = null;
  function h(type, props) {
    var children = [].slice.call(arguments, 2);
    return React.createElement.apply(React, [type, props].concat(children));
  }

  function cardSwatchStyle(id) {
    var map = {
      aurora: 'linear-gradient(135deg,#243b7a,#5b8cff 55%,#9f7bff)',
      graphite: 'linear-gradient(135deg,#1b1c20,#3a3d45 60%,#5a5f6b)',
      ember: 'linear-gradient(135deg,#3a2114,#d8732f 60%,#f0b25a)',
      jade: 'linear-gradient(135deg,#12261f,#2f8f6b 60%,#7fd0a8)',
      daylight: 'linear-gradient(135deg,#f4f5f7,#dfe3ea 60%,#c9d2e0)',
      obsidian: 'linear-gradient(135deg,#000,#111 60%,#262626)',
      sakura: 'linear-gradient(135deg,#3a2430,#e08aa8 60%,#f4c6d6)',
    };
    return { background: map[id] || map.aurora };
  }

  /** 外观设置区组件：只依赖 class 名，不依赖 DSH 内部 CSS Modules。 */
  function AppearanceSection() {
    try {
      return renderSection();
    } catch (e) {
      // 组件里任何异常都会让整个 section 变成空白。这里兜住并显示出来，
      // 至少用户能看到哪里坏了，而不是一片空白。
      window.__NEXUS_APPEARANCE_RENDER_ERR__ = String((e && e.stack) || e);
      return h('div', { className: 'nxap-wrap' },
        h('p', { className: 'nxap-desc' }, '外观面板渲染失败：' + String((e && e.message) || e)));
    }
  }

  function renderSection() {
    ensureStyle();
    var [env, setEnv] = React.useState(null);
    var [health, setHealth] = React.useState(null);
    var [, force] = React.useReducer(function (n) { return n + 1; }, 0);

    React.useEffect(function () {
      refreshSettings();
      kernelHealth().then(setHealth).catch(function () {});
      tauriInvoke('nexus_env', {}).then(setEnv).catch(function () {});
      var id = setInterval(function () {
        kernelHealth().then(setHealth).catch(function () {});
      }, 5000);
      return function () { clearInterval(id); };
    }, []);

    var pick = function (key, value) {
      patchSettings({ [key]: value });
      force();
    };

    function skinCards() {
      return h('div', { className: 'nxap-grid' }, SKINS.map(function (s) {
        return h('div', {
          key: s.id,
          className: 'nxap-card',
          'data-on': settings.skin === s.id ? '1' : '0',
          role: 'button',
          tabIndex: 0,
          onClick: function () { pick('skin', s.id); },
          onKeyDown: function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick('skin', s.id); } },
        },
          h('div', { className: 'nxap-sw', style: cardSwatchStyle(s.id) }),
          h('div', { className: 'nxap-card-name' }, s.name),
          h('div', { className: 'nxap-card-hint' }, s.hint));
      }));
    }

    function segmented(list, key) {
      return h('div', { className: 'nxap-seg' }, list.map(function (item) {
        return h('button', {
          key: item.id,
          type: 'button',
          'data-on': settings[key] === item.id ? '1' : '0',
          onClick: function () { pick(key, item.id); },
        }, item.name);
      }));
    }

    function slider(label, key, min, max, step, format, onCommit) {
      var v = settings[key] == null ? 1 : settings[key];
      if (onCommit && key in wall()) v = wall()[key];
      return h('div', { className: 'nxap-row', key: key },
        h('span', { className: 'nxap-row-label' }, label),
        h('input', {
          className: 'nxap-range',
          type: 'range', min: min, max: max, step: step, value: v,
          style: { flex: '1 1 auto', maxWidth: '320px' },
          onChange: onCommit
            ? function (e) { onCommit(parseFloat(e.target.value)); }
            : function (e) { pick(key, parseFloat(e.target.value)); },
        }),
        h('span', { className: 'nxap-row-value' }, format ? format(v) : String(v)));
    }

    // ── 壁纸状态与写入 ─────────────────────────────────────────────────
    // 壁纸实际由外壳绘制（inject.js 的 mountWallpaper），插件这边只负责
    // 把选择写进设置；外壳监听 apply_settings 后立刻套用。
    function wall() {
      return settings.wall || { enabled: true, image: '', opacity: 1, blur: 0, veil: 0.42, scale: 1.06 };
    }
    function wallList() {
      return globalThis.__NEXUS_WALLPAPERS__ || [];
    }
    function pickWall(patch) {
      patchSettings({ wall: Object.assign({}, wall(), patch) });
    }
    function applyWall(name) {
      var done = function (dataUrl) {
        pickWall({ name: name, image: dataUrl });
      };
      try {
        tauriInvoke('wallpaper_data', { name: name })
          .then(done)
          .catch(function () { done(''); });
      } catch (e) { done(''); }
    }

    function section(title, desc, children) {
      return h('section', { className: 'nxap-sec' },
        h('h3', { className: 'nxap-title' }, title),
        desc ? h('p', { className: 'nxap-desc' }, desc) : null,
        children);
    }

    var kernelLabel = !health ? '检测中…'
      : health.ok ? (health.authenticated ? '运行中 · 已认证' : '运行中')
      : (health.reason || '未连接');

    var kernelState = !health ? '' : health.ok ? (health.authenticated ? 'ok' : 'auth') : 'down';

    return h('div', { className: 'nxap-wrap' },

      section('皮肤', '全部通过改写 DSH 设计令牌实现，插件零感知，切换即时生效。', skinCards()),

      section('密度与圆角', '影响行高、内边距与各处圆角半径。',
        h('div', null,
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, '界面密度'),
            segmented(DENSITIES, 'density')),
          slider('圆角倍率', 'radius', 0.4, 1.8, 0.05, function (v) { return v.toFixed(2) + '×'; }),
          slider('字号倍率', 'fontScale', 0.8, 1.35, 0.01, function (v) { return Math.round(v * 100) + '%'; }),
          slider('高光强度', 'glow', 0, 2, 0.05, function (v) { return v.toFixed(2) + '×'; }))),

      section('动效与材质', '动效可整体关闭，材质依赖 Windows 11 的 Mica/Acrylic。',
        h('div', null,
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, '动效'),
            segmented(MOTIONS, 'motion')),
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, '窗口材质'),
            segmented(MATERIALS, 'material')))),

      section('壁纸', '铺在整窗最底层，所有玻璃面板浮在它上面。图片放在外壳 ui/wallpapers/ 目录，刷新即可出现在这里。',
        h('div', null,
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, '启用壁纸'),
            h('div', { className: 'nxap-seg' },
              h('button', {
                type: 'button',
                'data-on': wall().enabled !== false ? '1' : '0',
                onClick: function () { pickWall({ enabled: wall().enabled === false }); },
              }, wall().enabled !== false ? '已开启' : '已关闭'))),
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, '选择图片'),
            h('select', {
              className: 'nxap-select',
              value: wall().name || 'wallpaper.jpg',
              onChange: function (e) { applyWall(e.target.value); },
            }, (wallList().length ? wallList() : ['wallpaper.jpg']).map(function (n) {
              return h('option', { key: n, value: n }, n);
            }))),
          slider('壁纸亮度', 'opacity', 0.2, 1, 0.05, function (v) { return Math.round(v * 100) + '%'; }, function (v) { pickWall({ opacity: v }); }),
          slider('壁纸模糊', 'blur', 0, 24, 1, function (v) { return v + 'px'; }, function (v) { pickWall({ blur: v }); }),
          slider('压暗强度', 'veil', 0, 0.9, 0.02, function (v) { return Math.round(v * 100) + '%'; }, function (v) { pickWall({ veil: v }); }),
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, '自定义图片'),
            h('button', {
              type: 'button',
              className: 'nxap-btn',
              onClick: function () {
                var p = tauriInvoke('open_wallpaper_dir', {});
                if (p) p.then(function (dir) { toast('已打开：' + dir); });
              },
            }, '打开壁纸目录')))),

      section('字体', '只覆盖正文与 UI 字体族，代码字体保持 DSH 自带栈。',
        h('div', { className: 'nxap-row' },
          h('span', { className: 'nxap-row-label' }, '界面字体'),
          h('select', {
            className: 'nxap-select',
            value: settings.font || '',
            onChange: function (e) { pick('font', e.target.value); },
          }, FONTS.map(function (f) {
            return h('option', { key: f.id || 'default', value: f.id }, f.name);
          })))),

      section('标题栏状态栏', '底部的内核状态、皮肤名与快捷键提示默认隐藏，需要时在这里打开。',
        h('div', { className: 'nxap-row' },
          h('span', { className: 'nxap-row-label' }, '显示窗口底部状态栏'),
          h('div', { className: 'nxap-seg' },
            h('button', {
              type: 'button',
              'data-on': settings.showStatusBar ? '1' : '0',
              onClick: function () { pick('showStatusBar', !settings.showStatusBar); },
            }, settings.showStatusBar ? '已开启' : '已关闭')))),

      h('hr', { className: 'nxap-hr' }),

      section('内核', '渲染内核决定窗口用什么加载 DSH 页面。WebView2 是 Windows 原生组件、轻快；Chromium 是完整浏览器内核，可深度嵌入与自定。',
        h('div', null,
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, '渲染内核'),
            h('select', {
              className: 'nxap-select',
              value: settings.engine || 'webview2',
              onChange: function (e) { pick('engine', e.target.value); },
            }, ENGINES.map(function (g) {
              return h('option', { key: g.id, value: g.id }, g.name);
            }))),
          h('p', { className: 'nxap-desc' }, '切换内核需要重启窗口才能生效（下次启动按新内核加载）。'),
          h('div', { className: 'nxap-row' },
            h('span', { className: 'nxap-row-label' }, 'Chromium 路径'),
            h('input', {
              className: 'nxap-input',
              type: 'text',
              placeholder: '留空则自动查找 Chrome / Edge',
              defaultValue: settings.chromium_path || '',
              onBlur: function (e) { pick('chromium_path', e.target.value.trim()); },
            })),
          h('div', { className: 'nxap-table' },
            h('div', { className: 'nxap-kv' },
              h('span', { className: 'nxap-dot', 'data-state': kernelState }),
              h('b', null, '状态'),
              h('span', null, kernelLabel)),
            h('div', { className: 'nxap-kv' },
              h('b', null, '地址'),
              h('span', { className: 'nxap-code' }, (env && env.kernel && env.kernel.url) ? String(env.kernel.url).replace(/token=[^&]+/, 'token=•••') : '—')),
            h('div', { className: 'nxap-kv' },
              h('b', null, '进程'),
              h('span', null, (env && env.kernel && env.kernel.pid) ? ('PID ' + env.kernel.pid + ' · 端口 ' + env.kernel.port) : '—')),
            h('div', { className: 'nxap-kv' },
              h('b', null, '外壳'),
              h('span', null, (env && env.versions) ? ('Nexus ' + (env.versions.nexus || '?') + ' · Tauri ' + (env.versions.tauri || '?')) : '—'))))),

      section('安装位置', null,
        h('p', { className: 'nxap-desc' },
          'Nexus 只是个外壳，真正干活的是本机的 DeepSeek Harness。下面填它装在哪 —— ',
          '留空表示自动探测。免安装版把这个路径指过去就能用。'),
        h('div', { className: 'nxap-row' },
          h('div', { className: 'nxap-field' },
            h('label', null, 'DSH 安装目录'),
            h('input', {
              className: 'nxap-input', type: 'text', spellcheck: false,
              placeholder: '自动探测（例如 D:\\DeepSeek Harness）',
              defaultValue: env && env.setup ? (env.setup.detectedRoot || '') : '',
              onBlur: function (e) {
                var v = String(e.target.value || '').trim();
                if (!v) {
                  pickRoot('');
                  return;
                }
                var p = tauriInvoke('validate_dsh_root', { path: v });
                if (!p) { pickRoot(v); return; }
                p.then(function (ok) {
                  pickRoot(String(ok || v));
                  toast('安装目录已设为 ' + ok);
                }).catch(function (err) {
                  toast('这个目录不对：' + err);
                });
              },
            })),
          h('button', {
            className: 'nxap-btn', type: 'button',
            onClick: function () {
              var p = tauriInvoke('setup_status', {});
              if (!p) return;
              p.then(function (st) { setEnv(Object.assign({}, env || {}, { setup: st })); })
                .catch(function (e) { toast('读取状态失败：' + e); });
            },
          }, '重新检测')),
        h('div', { className: 'nxap-kv' },
          h('b', null, '检测结果'),
          h('span', null, env && env.setup
            ? (env.setup.rootOk ? ('✓ ' + env.setup.detectedRoot) : ('✗ 没找到，需要手动指定'))
            : '未检测')),
        h('div', { className: 'nxap-kv' },
          h('b', null, '数据目录'),
          h('span', { className: 'nxap-code' }, env && env.setup ? (env.setup.home || '—') : '—')),
        h('div', { className: 'nxap-desc' },
          '数据目录里只放本机自己产生的会话和配置；从官方版播种时只带插件代码，不带工作区与账号。')),

      section('快捷键', null,
        h('div', { className: 'nxap-table' }, SHORTCUTS.map(function (row) {
          return h('div', { className: 'nxap-kv', key: row[0] },
            kbd(row[0]),
            h('span', null, row[1]));
        }))),

      section('动作', null,
        h('div', { className: 'nxap-actions' },
          h('button', {
            className: 'nxap-btn', type: 'button',
            onClick: function () { refreshSettings(); kernelHealth().then(setHealth).catch(function () {}); },
          }, '刷新状态'),
          h('button', {
            className: 'nxap-btn', type: 'button',
            onClick: function () {
              var p = tauriInvoke('restart_kernel', {});
              if (p) p.catch(function () {});
            },
          }, '重启内核'),
          h('button', {
            className: 'nxap-btn', type: 'button',
            onClick: function () { try { location.reload(); } catch (e) {} },
          }, '重载窗口'),
          h('button', {
            className: 'nxap-btn', 'data-tone': 'primary', type: 'button',
            onClick: function () {
              var p = tauriInvoke('toggle_devtools', {});
              if (p) p.catch(function () {});
            },
          }, '开发者工具'))),

      section('关于外观', null,
        h('p', { className: 'nxap-desc' },
          '这个「外观」区由 @nexus/appearance 客户端插件提供，注册在 DSH 的 settings.section 插槽上，order=55。',
          '它对 DSH 原版同样有效：没有 Nexus 外壳时会退化为 localStorage 保存，不会影响插件体系。'))
    );
  }

  // ── 插件安装 ──────────────────────────────────────────────────────────────

  var PLUGIN_ID = '@nexus/appearance';
  var NS = 'nexus-appearance';

  var LOCALE_ZH = {
    'section.appearance': '外观',
  };

  /** 取得 React：优先用 loader 注入的 require（factory 的第一个参数），
   *  它先查 staticModules 种子表，'react' 是平台种子词。 */
  function resolveReact(require) {
    try {
      if (typeof require === 'function') {
        var r = require('react');
        if (r && typeof r.createElement === 'function') return r;
      }
    } catch (e) { /* 落到全局兜底 */ }
    var g = globalThis;
    return g.React || (g.__DSH_REACT__ || null);
  }

  // ── 快捷键：真的绑上，不是只写一行字 ─────────────────────────────────
  // Ctrl+K 命令面板 / Ctrl+J 插件面板是 DSH 自带的，这里只负责「外观」相关的：
  // Ctrl+, 打开外观设置、Ctrl+Shift+K 循环换皮肤、F11 全屏、F12 开发者工具。
  function cycleSkin() {
    var ids = SKINS.map(function (s) { return s.id; });
    var i = ids.indexOf(settings.skin);
    var next = ids[(i + 1) % ids.length];
    patchSettings({ skin: next });
    return next;
  }

  function clickByText(selectors, texts) {
    for (var s = 0; s < selectors.length; s++) {
      var nodes = document.querySelectorAll(selectors[s]);
      for (var n = 0; n < nodes.length; n++) {
        var el = nodes[n];
        var t = (el.textContent || '').trim();
        for (var k = 0; k < texts.length; k++) {
          if (t === texts[k] || t.indexOf(texts[k]) === 0) { el.click(); return true; }
        }
      }
    }
    return false;
  }

  var hotkeysBound = false;
  function bindHotkeys() {
    if (hotkeysBound) return;
    hotkeysBound = true;
    document.addEventListener('keydown', function (e) {
      var mod = e.ctrlKey || e.metaKey;
      var key = (e.key || '').toLowerCase();

      // Ctrl+, —— 打开设置并切到「外观」
      if (mod && (key === ',' || e.code === 'Comma')) {
        e.preventDefault();
        // DSH 自己的设置入口文案就是「设置」，点它比伪造事件可靠。
        if (!clickByText(['button', '[role="button"]', 'a'], ['设置'])) {
          // 退路：直接对壳层派发一次打开设置的事件
          try {
            window.dispatchEvent(new CustomEvent('nexus:open-settings', { detail: { section: 'appearance' } }));
          } catch (err) {}
        }
        setTimeout(function () {
          try {
            var tabs = document.querySelectorAll('[role="tab"],[role="button"],button,li,a');
            for (var i = 0; i < tabs.length; i++) {
              if ((tabs[i].textContent || '').trim() === '外观') { tabs[i].click(); break; }
            }
          } catch (err) {}
        }, 260);
        return;
      }

      // Ctrl+Shift+K —— 循环换皮肤
      if (mod && e.shiftKey && key === 'k') {
        e.preventDefault();
        var next = cycleSkin();
        toast('皮肤 → ' + next);
        return;
      }

      // F11 / F12 交给外壳处理（视频皮肤等插件也可能用到，不拦截）
    }, true);
  }

  var toastTimer = null;
  function toast(text) {
    try {
      var id = 'nexus-hotkey-toast';
      var el = document.getElementById(id);
      if (!el) {
        el = document.createElement('div');
        el.id = id;
        el.style.cssText = 'position:fixed;left:50%;bottom:64px;transform:translateX(-50%);z-index:2147483000;' +
          'padding:9px 16px;border-radius:10px;font-size:12px;line-height:1;pointer-events:none;' +
          'background:rgba(18,20,28,.86);color:#e8eaed;border:1px solid rgba(255,255,255,.14);' +
          'backdrop-filter:blur(18px) saturate(180%);box-shadow:0 10px 30px rgba(0,0,0,.45);' +
          'transition:opacity .22s, transform .22s;opacity:0;transform:translateX(-50%) translateY(8px)';
        (document.body || document.documentElement).appendChild(el);
      }
      el.textContent = text;
      el.style.opacity = '1';
      el.style.transform = 'translateX(-50%) translateY(0)';
      if (toastTimer) clearTimeout(toastTimer);
      toastTimer = setTimeout(function () {
        el.style.opacity = '0';
        el.style.transform = 'translateX(-50%) translateY(8px)';
      }, 1500);
    } catch (e) {}
  }

  function apply(ctx, require) {
    // 排查标记：和 dsh-video-skin 一样，状态直接挂在 window 上，页面里可读。
    window.__NEXUS_APPEARANCE_APPLY__ = true;
    window.__NEXUS_APPEARANCE_REACT__ = React ? 'ok' : 'null';

    // 折射滤镜是纯增强项，放到 apply 里做，避免 factory 体早期产生 DOM 副作用。
    bootRefractFilter();

    if (!React) {
      window.__NEXUS_APPEARANCE_ERR__ = 'react-null';
      log('无法取得 react，放弃注册');
      return;
    }

    if (ctx.locale && typeof ctx.locale.register === 'function') {
      try { ctx.locale.register(NS, { zh: LOCALE_ZH, en: LOCALE_ZH }); } catch (e) {}
    }

    bindHotkeys();

    var doRegister = function () {
      try {
        ctx.slots.register({
          name: 'settings.section',
          id: 'appearance',
          order: 55,
          // 与内置 section 一致：label 是 thunk，随 locale 变化。
          label: function () { return '外观'; },
          locale: NS,
        }, AppearanceSection);
        window.__NEXUS_APPEARANCE_REGISTERED__ = true;
        log('已注册 settings.section#appearance');
        applyToDom();
      } catch (e) {
        window.__NEXUS_APPEARANCE_ERR__ = String((e && e.message) || e);
        log('注册失败：', e && e.message ? e.message : e);
      }
    };

    if (ctx.slots && typeof ctx.slots.inject === 'function') {
      // 槽位由 ui-settings 声明，激活顺序不保证，必须走 inject 等待账本出现。
      ctx.slots.inject('settings.section', function () {
        window.__NEXUS_APPEARANCE_SLOT__ = true;
        return doRegister();
      });
    } else {
      doRegister();
    }
  }
  // ⚠️ React 必须在 factory 作用域**同步**取到，而且只取一次。
  // dsh-video-skin 就是 `var React = require('react')` 放在 factory 顶部。
  // 如果 lazy 到 apply 里再取，拿到的可能是另一个 React 副本（hook 调用 → error #321）。
  var modReact = null;
  try { modReact = resolveReact(require); } catch (e) { modReact = null; }
  if (modReact) React = modReact;
  window.__NEXUS_APPEARANCE_REACT__ = React ? 'ok' : 'null';

      var mod = { exports: {} };
      // 别用 apply.bind(null, undefined) —— 那会把 ctx 位绑成 undefined，
      // Cordis 传进来的 ctx 会顶到 require 的位置上，ctx.locale/ctx.slots 全是 undefined，
      // 注册静默失败、液态玻璃层永远不挂。必须包一层把 ctx 原样转交。
      mod.exports.apply = function (ctx) {
        return apply(ctx, require);
      };
      mod.exports.inject = ['slots', 'locale'];
      mod.exports.name = PLUGIN_ID;
      return mod.exports;
    }
  });
})();
