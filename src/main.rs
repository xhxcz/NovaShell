//! NovaShell —— 原生、轻量、快速的 Windows 外壳套件（Rust 实现）
//!
//! 用法：
//!   NovaShell.exe                 打开控制中心
//!   NovaShell.exe topbar          顶栏任务栏 + 开始菜单
//!   NovaShell.exe explorer [路径] 标签式文件管理器
//!   NovaShell.exe search          全盘搜索
//!   NovaShell.exe taskmgr         任务管理器
//!   NovaShell.exe clean           磁盘清理
//!   NovaShell.exe diskmap [路径]  磁盘空间地图
//!   NovaShell.exe photos [文件]   图片查看器
#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]

mod clean;
mod diskmap;
mod explorer;
mod launcher;
mod photos;
mod search;
mod sys;
mod taskmgr;
mod theme;
mod topbar;
mod util;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("settings");
    let rest: Vec<String> = args.iter().skip(2).cloned().collect();
    let first = rest.first().map(|s| s.as_str());

    match mode {
        "topbar" => topbar::run(first),
        "explorer" => explorer::run(first),
        "search" => search::run(first),
        "taskmgr" => taskmgr::run(first),
        "clean" => clean::run(first),
        "diskmap" => diskmap::run(first),
        "photos" => photos::run(first),
        "settings" | "--settings" | "" => launcher::run(),
        "--version" | "-v" => {
            util::message("NovaShell", &format!("NovaShell {}\nRust 原生实现", util::APP_VERSION));
        }
        other => {
            util::message(
                "NovaShell",
                &format!(
                    "未知参数：{}\n\n可用参数：topbar / explorer / search / taskmgr / clean / diskmap / photos / settings",
                    other
                ),
            );
        }
    }
}