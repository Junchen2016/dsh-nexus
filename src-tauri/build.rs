use std::fs;
use std::path::Path;

fn main() {
    // ── ui/inject.js 是 src/inject.js 的构建产物 ──────────────────────────────
    // WebView2 模式下 inject.js 走 include_str! 编译期嵌入；
    // Chromium 模式下壳层要从 http://127.0.0.1:<ui-port>/inject.js 拉取，
    // 所以每次构建都把它复制一份到 ui/ 下，保证两条路线内容一致。
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let src = Path::new(&manifest).join("src").join("inject.js");
    let dst = Path::new(&manifest)
        .parent()
        .expect("crate dir")
        .join("ui")
        .join("inject.js");
    if src.is_file() {
        if let Some(dir) = dst.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::copy(&src, &dst);
        println!("cargo:rerun-if-changed=src/inject.js");
    }

    // ── 自定义命令的 ACL 声明 ─────────────────────────────────────────────────
    // 内核页面来自 http://127.0.0.1:<随机端口>，属于非本地 origin，触发的是
    // remote IPC，同样要过 ACL 校验。没有 AppManifest 时 tauri-build 不会为
    // 自定义命令生成 allow-<command> 权限文件，capabilities/default.json 也就
    // 无从授权，invoke 一律被拒（Command xxx not allowed by ACL）。
    //
    // 注意：必须是 const。用 let 会因生命周期不够而报 E0597。
    const COMMANDS: &[&str] = &[
        "nexus_env",
        "apply_settings",
        "skin_css",
        "wallpaper_url",
        "wallpaper_data",
        "open_wallpaper_dir",
        "kernel_health",
        "restart_kernel",
        "window_control",
        "toggle_devtools",
        "open_external",
        "kill_kernel",
        "start_drag_window",
        "list_plugins",
        "read_plugin_source",
        "install_plugin_copy",
        "nexus_consent",
        "setup_status",
        "validate_dsh_root",
        "set_material",
        "pick_folder",
        "create_desktop_shortcut",
        "home_inspect",
        "home_migrate",
    ];

    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
