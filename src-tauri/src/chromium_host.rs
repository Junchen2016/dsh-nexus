//! Win32 宿主窗口 + Chromium 视图嵌入。
//!
//! 结构：
//!
//! ```text
//! ┌─ NexusHostWnd (WS_POPUP | WS_THICKFRAME, DWM 圆角, 无系统边框) ─┐
//! │ ┌─ 侧边玻璃条（我们自己画的标题栏） ─────────────────────────┐ │
//! │ │  N  Nexus  ● 内核正常        ⌘  ≡  ⛶   ─  □  ✕          │ │
//! │ └──────────────────────────────────────────────────────────┘ │
//! │ ┌─ Chrome_WidgetWin_1（SetParent 进来的 Chromium）──────────┐ │
//! │ │                                                            │ │
//! │ │                 Chromium 渲染的内核页面                     │ │
//! │ │                                                            │ │
//! │ └────────────────────────────────────────────────────────────┘ │
//! └────────────────────────────────────────────────────────────────┘
//! ```
//!
//! 为什么不用 Tauri 的窗口：Tauri 的窗口就是 WebView2 的容器，
//! 我们要的是"窗口是我的、里面装什么我说了算"。

use std::sync::Mutex;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, GetMonitorInfoW, MonitorFromWindow, HBRUSH, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    IsZoomed, LoadCursorW, LoadIconW, MoveWindow, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
    SetMenu, SetClassLongPtrW, SendMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    HICON, GWL_EXSTYLE, GWLP_USERDATA, HMENU, IDC_ARROW, MSG, GCLP_HICON, GCLP_HICONSM,
    WM_SETICON, ICON_BIG, ICON_SMALL,
    SC_MAXIMIZE, SC_MINIMIZE, SM_CXICON, SM_CYICON, SW_MAXIMIZE, SW_MINIMIZE, SW_SHOW, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOZORDER, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_EXITSIZEMOVE, WM_GETMINMAXINFO,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCHITTEST,
    WM_SYSCOMMAND, WNDCLASSEXW, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE, HTBOTTOM,
    HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    MINMAXINFO, SWP_SHOWWINDOW,
};

/// 标题栏高度（CSS px，随 DPI 缩放）。
pub const TITLEBAR_CSS: f32 = 44.0;

/// 宿主窗口回调里能拿到的共享上下文。
pub struct HostCtx {
    /// 嵌入的 Chromium 窗口句柄
    pub child: Mutex<HWND>,
    /// 拖拽/按钮的命中矩形（客户区坐标，CSS px→物理像素已换算）
    pub buttons: Mutex<Vec<(Rect, Hit)>>,
    /// 用户点了关闭按钮
    pub on_close: Box<dyn Fn() + Send + Sync>,
    /// 用户点了最大化/最小化
    pub on_window_action: Box<dyn Fn(WindowAction) + Send + Sync>,
    /// 标题栏文本
    pub title: Mutex<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, p: POINT) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Drag,
    Minimize,
    Maximize,
    Close,
    Palette,
    Drawer,
    Plugins,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowAction {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// 把 Chromium 窗口塞进宿主窗口。
///
/// 关键点：
///   - 去掉 `WS_POPUP | WS_CAPTION`，换成 `WS_CHILD`
///   - `SetParent` 之后必须 `MoveWindow`，否则它停在原来的屏幕位置上
///   - 子窗口需要 `WS_CLIPSIBLINGS` 才不会盖住标题栏
pub fn embed_child(parent: HWND, child: HWND, r: Rect) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_STYLE, WS_CAPTION, WS_CHILD, WS_POPUP,
    };

    unsafe {
        let style = GetWindowLongPtrW(child, GWL_STYLE) as u32;
        // 去掉 POPUP / CAPTION / THICKFRAME，加上 CHILD
        let new_style = (style & !(WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0))
            | WS_CHILD.0
            | WS_CLIPSIBLINGS.0
            | WS_VISIBLE.0;
        SetWindowLongPtrW(child, GWL_STYLE, new_style as isize);

        use windows::Win32::UI::WindowsAndMessaging::SetParent;
        SetParent(child, Some(parent)).map_err(|e| format!("SetParent 失败：{e}"))?;

        MoveWindow(child, r.x, r.y, r.w, r.h, true)
            .map_err(|e| format!("MoveWindow 失败：{e}"))?;
    }
    Ok(())
}

/// 宿主窗口骨架。`run_host` 会阻塞在当前线程的消息循环里。
/// 宿主窗口句柄。Chromium 模式下页面碰不到 Tauri，窗口操作只能走这条全局通道。
pub static HOST_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// 页面（通过 ui-server 的 `/__nexus/win`）请求的窗口动作。
pub fn request_window_action(action: &str) {
    use std::sync::atomic::Ordering;
    let raw = HOST_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        eprintln!("[nexus] 窗口动作 {action}：宿主窗口还没建好");
        return;
    }
    let hwnd = windows::Win32::Foundation::HWND(raw as *mut _);
    eprintln!("[nexus] 窗口动作 {action}");
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            IsZoomed, PostMessageW, ShowWindow, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, WM_CLOSE,
        };
        match action {
            "minimize" => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            "maximize" | "maximize_restore" | "toggle_maximize" => {
                let z = IsZoomed(hwnd).as_bool();
                let _ = ShowWindow(hwnd, if z { SW_RESTORE } else { SW_MAXIMIZE });
            }
            "restore" => {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            "close" => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            other => eprintln!("[nexus] 未知窗口动作 {other}"),
        }
    }
}

pub fn run_host(
    title: &str,
    width: i32,
    height: i32,
    ctx: HostCtx,
    on_ready: Box<dyn FnOnce(HWND) + Send>,
) -> Result<(), String> {
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandle: {e}"))?;

        let class_name: Vec<u16> = "NexusHostWnd\0".encode_utf16().collect();

        // 从 exe 资源里取窗口图标（tauri-build 会把 icons/icon.ico 编进 GROUP_ICON=32512）。
        // LoadImageW + LR_SHARED 才是正确姿势：LoadIconW(None, 32512) 会拿到系统默认图标。
        let (big_icon, small_icon) = {
            use windows::Win32::UI::WindowsAndMessaging::{LoadImageW, IMAGE_ICON, LR_SHARED};
            let sm_cx = GetSystemMetrics(SM_CXICON);
            let sm_cy = GetSystemMetrics(SM_CYICON);
            let load = |cx: i32, cy: i32| -> Option<HICON> {
                LoadImageW(
                    None,
                    windows::core::PCWSTR(32512 as *const u16),
                    IMAGE_ICON,
                    cx,
                    cy,
                    LR_SHARED,
                )
                .ok()
                .map(|h| HICON(h.0))
                .filter(|ic| !ic.is_invalid())
            };
            // 任务栏要 32px（大图标），Alt+Tab / 标题栏要 16px（小图标）
            let big = load(sm_cx.max(32), sm_cy.max(32));
            let small = load(sm_cx.min(16).max(16), sm_cy.min(16).max(16));
            let big = big.or(small).unwrap_or_default();
            let small = small.or(Some(big)).unwrap_or_default();
            (big, small)
        };
        eprintln!(
            "[nexus] 宿主窗口图标：big={:?} small={:?}",
            big_icon.0, small_icon.0
        );

        let wc = WNDCLASSEXW {            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance.into(),
            hIcon: big_icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x0012_0f0d)),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            hIconSm: small_icon,
        };

        if RegisterClassExW(&wc) == 0 {
            return Err("RegisterClassExW 失败".into());
        }

        // WS_POPUP + WS_THICKFRAME：有缩放边框但无系统标题栏
        let style = WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU;

        let title_w: Vec<u16> = format!("{title}\0").encode_utf16().collect();

        let hwnd = CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            style,
            GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) / 2 - width / 2,
            GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN) / 2 - height / 2,
            width,
            height,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(|e| format!("CreateWindowExW 失败：{e}"))?;

        if hwnd.0.is_null() {
            return Err("CreateWindowExW 返回空句柄".into());
        }

        HOST_HWND.store(hwnd.0 as isize, std::sync::atomic::Ordering::SeqCst);

        // 窗口建好后再显式推一次图标：注册类时 hIcon 偶尔不生效
        // （尤其是 exe 资源图标在进程启动早期还没被解析时）。
        if !big_icon.is_invalid() {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(windows::Win32::Foundation::WPARAM(ICON_BIG as usize)),
                Some(windows::Win32::Foundation::LPARAM(big_icon.0 as isize)),
            );
            let _ = SetClassLongPtrW(hwnd, GCLP_HICON, big_icon.0 as isize);
        }
        if !small_icon.is_invalid() {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(windows::Win32::Foundation::WPARAM(ICON_SMALL as usize)),
                Some(windows::Win32::Foundation::LPARAM(small_icon.0 as isize)),
            );
            let _ = SetClassLongPtrW(hwnd, GCLP_HICONSM, small_icon.0 as isize);
        }

        // 把 ctx 挂到窗口上，wndproc 里取
        let boxed = Box::new(ctx);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(boxed) as isize);

        // DWM：Windows 11 圆角 + 深色标题栏
        let corner = DWM_WINDOW_CORNER_PREFERENCE(DWMWCP_ROUND.0);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);

        on_ready(hwnd);

        // 消息循环
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn ctx_of(hwnd: HWND) -> Option<&'static HostCtx> {
    unsafe {
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const HostCtx;
        p.as_ref()
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            // 客户区铺满整个窗口（连系统标题栏的位置也归我们）
            if w.0 != 0 {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, w, l)
        }

        WM_NCHITTEST => {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt).ok();
            let mut wr = RECT::default();
            windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr).ok();

            let border = 8;
            let on_left = pt.x < wr.left + border;
            let on_right = pt.x >= wr.right - border;
            let on_top = pt.y < wr.top + border;
            let on_bottom = pt.y >= wr.bottom - border;

            // 最大化时不能再从边缘拉伸
            let maximized = IsZoomed(hwnd).as_bool();
            if !maximized {
                if on_top && on_left {
                    return LRESULT(HTTOPLEFT as isize);
                }
                if on_top && on_right {
                    return LRESULT(HTTOPRIGHT as isize);
                }
                if on_bottom && on_left {
                    return LRESULT(HTBOTTOMLEFT as isize);
                }
                if on_bottom && on_right {
                    return LRESULT(HTBOTTOMRIGHT as isize);
                }
                if on_left {
                    return LRESULT(HTLEFT as isize);
                }
                if on_right {
                    return LRESULT(HTRIGHT as isize);
                }
                if on_top {
                    return LRESULT(HTTOP as isize);
                }
                if on_bottom {
                    return LRESULT(HTBOTTOM as isize);
                }
            }

            // 标题栏区域：按钮区让给客户区处理，其余算拖动
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let dpi = GetDpiForWindow(hwnd);
            let scale = dpi as f32 / 96.0;
            let bar_h = (TITLEBAR_CSS * scale) as i32;

            let mut client_pt = pt;
            windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut client_pt);

            if client_pt.y < bar_h {
                if let Some(ctx) = ctx_of(hwnd) {
                    let buttons = ctx.buttons.lock().unwrap();
                    for (r, hit) in buttons.iter() {
                        if r.contains(client_pt) {
                            return match hit {
                                Hit::Drag => LRESULT(HTCAPTION as isize),
                                _ => LRESULT(HTCLIENT as isize),
                            };
                        }
                    }
                }
                return LRESULT(HTCAPTION as isize);
            }

            LRESULT(HTCLIENT as isize)
        }

        WM_LBUTTONDOWN => {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt).ok();
            windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);

            if let Some(ctx) = ctx_of(hwnd) {
                let buttons = ctx.buttons.lock().unwrap();
                for (r, hit) in buttons.iter() {
                    if r.contains(pt) && *hit != Hit::Drag {
                        let action = match hit {
                            Hit::Minimize => Some(WindowAction::Minimize),
                            Hit::Maximize => Some(if IsZoomed(hwnd).as_bool() {
                                WindowAction::Restore
                            } else {
                                WindowAction::Maximize
                            }),
                            Hit::Close => Some(WindowAction::Close),
                            _ => None,
                        };
                        if let Some(a) = action {
                            drop(buttons);
                            (ctx.on_window_action)(a);
                            return LRESULT(0);
                        }
                    }
                }
            }
            DefWindowProcW(hwnd, msg, w, l)
        }

        WM_LBUTTONDBLCLK => {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt).ok();
            windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);

            if let Some(ctx) = ctx_of(hwnd) {
                let dpi = GetDpiForWindow(hwnd);
                let scale = dpi as f32 / 96.0;
                let bar_h = (TITLEBAR_CSS * scale) as i32;
                if pt.y < bar_h {
                    let buttons = ctx.buttons.lock().unwrap();
                    let on_button = buttons.iter().any(|(r, h)| *h != Hit::Drag && r.contains(pt));
                    drop(buttons);
                    if !on_button {
                        (ctx.on_window_action)(if IsZoomed(hwnd).as_bool() {
                            WindowAction::Restore
                        } else {
                            WindowAction::Maximize
                        });
                        return LRESULT(0);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, w, l)
        }

        WM_GETMINMAXINFO => {
            let mmi = &mut *(l.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = 900;
            mmi.ptMinTrackSize.y = 560;
            LRESULT(0)
        }

        WM_EXITSIZEMOVE => {
            // 窗口尺寸变了，重新铺 Chromium 子窗口
            if let Some(ctx) = ctx_of(hwnd) {
                relayout(hwnd, ctx);
            }
            LRESULT(0)
        }

        WM_SYSCOMMAND => {
            let cmd = w.0 as u32 & 0xFFF0;
            if cmd == SC_MINIMIZE || cmd == SC_MAXIMIZE {
                return DefWindowProcW(hwnd, msg, w, l);
            }
            DefWindowProcW(hwnd, msg, w, l)
        }

        WM_DPICHANGED => {
            if let Some(ctx) = ctx_of(hwnd) {
                relayout(hwnd, ctx);
            }
            DefWindowProcW(hwnd, msg, w, l)
        }

        WM_CLOSE => {
            if let Some(ctx) = ctx_of(hwnd) {
                (ctx.on_close)();
            }
            DestroyWindow(hwnd).ok();
            LRESULT(0)
        }

        WM_DESTROY => {
            let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HostCtx;
            if !p.is_null() {
                drop(Box::from_raw(p));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// 计算 Chromium 子窗口应该占的矩形（去掉标题栏）。
pub fn content_rect(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
        let dpi = GetDpiForWindow(hwnd);
        let scale = dpi as f32 / 96.0;
        let bar = (TITLEBAR_CSS * scale) as i32;
        Rect {
            x: 0,
            y: bar,
            w: r.right - r.left,
            h: (r.bottom - r.top - bar).max(1),
        }
    }
}

pub fn relayout(hwnd: HWND, ctx: &HostCtx) {
    let child = *ctx.child.lock().unwrap();
    if child.0.is_null() {
        return;
    }
    let r = content_rect(hwnd);
    unsafe {
        let _ = MoveWindow(child, r.x, r.y, r.w, r.h, true);
    }
}

/// 生成按钮命中区域（用 CSS 布局的镜像，前端那边是同一套数字）。
pub fn build_button_rects(win_w: i32, scale: f32) -> Vec<(Rect, Hit)> {
    let h = TITLEBAR_CSS * scale;
    let mut v = Vec::new();

    // 右侧窗口按钮：close / max / min，每个 46 CSS px 宽
    let bw = (46.0 * scale) as i32;
    let bh = h as i32;
    v.push((
        Rect {
            x: win_w - bw,
            y: 0,
            w: bw,
            h: bh,
        },
        Hit::Close,
    ));
    v.push((
        Rect {
            x: win_w - bw * 2,
            y: 0,
            w: bw,
            h: bh,
        },
        Hit::Maximize,
    ));
    v.push((
        Rect {
            x: win_w - bw * 3,
            y: 0,
            w: bw,
            h: bh,
        },
        Hit::Minimize,
    ));

    // 左侧品牌区不可点，中间是拖拽
    v.push((
        Rect {
            x: 0,
            y: 0,
            w: win_w - bw * 3,
            h: bh,
        },
        Hit::Drag,
    ));

    v
}
