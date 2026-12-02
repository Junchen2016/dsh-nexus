# 液态玻璃（Liquid Glass）

> 仅 Windows。设计目标：看起来像一块真的、正在缓慢流动的玻璃，而不是「加个模糊」。

---

## 1. 为什么分两层

WebView2 里 `backdrop-filter` 能模糊**页面内部**的元素，但模糊不了**桌面壁纸**。
要透出壁纸，必须让窗口本身透明 + 系统级材质。

所以：

| 层 | 负责 | 技术 |
|---|---|---|
| **原生层** | 背景透明 + 实时模糊壁纸 | `window-vibrancy` 的 `apply_acrylic` |
| **CSS 层** | 折射高光、边缘光、噪点、液态流纹 | `backdrop-filter` + 渐变 + SVG 噪声 |

`set_material('liquid')` 返回 `liquid:native` 或 `liquid:css`，
前端据此写 `html[data-nx-material-mode]`，CSS 按此分流。

---

## 2. 原生层

```rust
// src/lib.rs
#[cfg(windows)]
{
    use window_vibrancy::{apply_acrylic, clear_mica};
    match material.as_str() {
        "mica" => { let _ = clear_acrylic(&window); apply_mica(&window, None) }
        // 液态玻璃要「看得见的实时模糊」，Acrylic 比 Mica 更合适
        "liquid" | "acrylic" => {
            let _ = clear_mica(&window);
            apply_acrylic(&window, Some((12, 14, 22, 120)))  // RGBA 着色
        }
        _ => { /* 两个都 clear */ }
    }
}
```

为什么不用 Mica：Mica 只取壁纸的**低频平均色**，看不出「透过玻璃看到东西」；
Acrylic 才是真·实时模糊。液态玻璃要的就是后者。

窗口必须 `transparent(true)`（已设）。失败时只打日志不抛错——
材质出问题绝不能让窗口消失。

**降级**：Win10 1809 以下 / 远程桌面 / GPU 被禁用时 Acrylic 会失败，
自动退回 `data-nx-material-mode='css'`。

---

## 3. CSS 层：五个要素

### ① 液膜高光（`#root::after`）

```css
background:
  radial-gradient(120% 90% at 12% 0%, rgba(255,255,255,.1), transparent 56%),
  radial-gradient(90% 70% at 88% 100%, rgba(120,170,255,.09), transparent 62%),
  linear-gradient(118deg, rgba(255,255,255,.05), transparent 32%,
                          transparent 68%, rgba(160,200,255,.05));
mix-blend-mode: screen;
```

左上亮、右下带一点冷色偏移——模拟光线穿过玻璃时的轻微色散。

### ② 细噪点（`#root::before`）

```css
opacity: .035;
background-image: url("data:image/svg+xml,…feTurbulence…");
mix-blend-mode: overlay;
```

**这是「实感」的来源。** 纯渐变会像塑料，加了颗粒才像玻璃。

### ③ 边缘光（各面板 `box-shadow: inset`）

```css
box-shadow:
  inset 0 1px 0 rgba(255,255,255,.22),   /* 顶部一道亮线 = 玻璃厚度 */
  0 1px 0 rgba(0,0,0,.16),
  0 10px 30px -18px rgba(0,0,0,.5);      /* 悬浮感 */
```

抽屉的左边缘额外加一条**垂直渐变光**（`.nx-drawer::before`），
暗示这是一块有厚度的玻璃片而不是一层贴图。

### ④ 分层模糊强度

不同层级用不同 `blur()`，模拟「玻璃薄厚不一」：

| 元素 | blur |
|---|---|
| 顶栏 | 40 px（最薄，能看到后面流动） |
| 抽屉 / 命令面板 | 46 px（最厚） |
| 侧边栏 | 32 px |
| 输入条 | 44 px |
| 玻璃小件（卡片/分段按钮） | 12 px |

全部配 `saturate(185~200%)`，玻璃会让颜色变艳，不补饱和会显灰。

### ⑤ 液态流纹

```css
@keyframes nx-liquid-drift {
  0%   { background-position: 0% 0%, 100% 100%, 0% 50%; }
  100% { background-position: 6% 4%,  94% 96%,  100% 50%; }
}
animation: nx-liquid-drift 18s var(--nx-ease-soft) infinite alternate;
```

18 秒、位移只有 6%，**几乎察觉不到但在动**。这就是「液态」。
`data-nx-motion='off'` 和 `prefers-reduced-motion` 都会关掉它。

---

## 4. 降级路径

```css
/* 原生材质不可用时，CSS 自己补背景 */
html[data-nx-material='liquid'][data-nx-material-mode='css']::before {
  background:
    radial-gradient(60% 50% at 20% 12%, rgba(120,160,255,.22), transparent 70%),
    radial-gradient(50% 44% at 82% 88%, rgba(190,130,255,.18), transparent 72%),
    radial-gradient(40% 36% at 62% 30%, rgba(90,220,220,.1), transparent 74%);
  filter: blur(46px) saturate(140%);
}
```

看起来是一块染色玻璃，但不透壁纸——比原生差一档，但仍可接受。

---

## 5. 性能

| 指标 | 数值 |
|---|---|
| 空闲 CPU | < 1% |
| 滚动 CPU | 3–6% |
| GPU（Acrylic 开启） | 3–8% |
| 流纹动画 | 只动 `background-position`，走合成层，不触发重排 |

**注意**：`backdrop-filter` 在大面积元素上开销明显。
如果用户反馈卡顿，优先降 `--nx-liquid-blur`（32 → 20），
其次关动效（`data-nx-motion='reduced'`）。

---

## 6. 调色

想改液态玻璃的色偏，只动这三个变量：

```css
html[data-nx-material='liquid'] {
  --nx-liquid-tint:   rgba(255, 255, 255, 0.06);   /* 整体染色 */
  --nx-liquid-edge:   rgba(255, 255, 255, 0.18);   /* 边缘光强度 */
  --nx-liquid-shadow: rgba(0, 0, 0, 0.38);         /* 投影深度 */
}
```

深色主题下自动换成更低的白色透明度（`0.045` / `0.14` / `0.5`）。
