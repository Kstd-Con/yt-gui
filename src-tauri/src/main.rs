// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// 判断是否以命令行诊断模式启动
fn cli_mode(args: &[String]) -> bool {
    if args.len() >= 3 && args[1] == "--probe" {
        return true;
    }
    args.len() >= 2 && args[1] == "--install-core"
}

/// release 版是 windows_subsystem = "windows"，运行时没有控制台。
/// 走 CLI 诊断时必须先接管/新建控制台，否则 println! 全部丢失，
/// 远程支持时拿不到任何输出。
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
        fn AllocConsole() -> i32;
    }
    unsafe {
        // ATTACH_PARENT_PROCESS = -1；失败说明没有父控制台（双击运行），新建一个
        if AttachConsole(u32::MAX) == 0 {
            AllocConsole();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    #[cfg(windows)]
    if cli_mode(&args) {
        attach_console();
    }

    if args.len() >= 3 && args[1] == "--probe" {
        yt_gui_lib::run_probe_cli(&args[2]);
        return;
    }
    // 离线诊断：直接在应用环境里安装/更新核心组件，便于远程支持
    if args.len() >= 2 && args[1] == "--install-core" {
        let target = args.get(2).map(|s| s.as_str()).unwrap_or("all");
        yt_gui_lib::run_install_cli(target);
        return;
    }
    yt_gui_lib::run()
}
