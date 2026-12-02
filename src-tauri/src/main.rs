// 绝对不要在 Windows 上出现控制台窗口。
//
// 这里刻意不加 `#[cfg(not(debug_assertions))]` 条件：
// 本项目的日常构建走 `--profile nexus`，而它是 `release` 的派生 profile，
// 仍然带着 `debug_assertions`，条件属性会失效、黑框会一直跟着窗口弹出来。
// 直接无条件设 windows_subsystem，任何 profile 下都没有控制台。
//
// 想看 stdout/stderr 时用 `cargo run --example console` 或写日志文件。
#![windows_subsystem = "windows"]

fn main() {
    nexus_lib::run()
}
