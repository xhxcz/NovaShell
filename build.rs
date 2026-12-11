//! 把清单（Common Controls v6 + DPI 感知）与版本信息写入 exe。
//! 只对 Windows 目标生效；Linux/macOS 上 cargo check 不会报错。

fn main() {
    println!("cargo:rerun-if-changed=res/res.rc");
    println!("cargo:rerun-if-changed=res/NovaShell.manifest");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    // 交叉编译时可用 WINDRES 环境变量指定 windres 路径
    embed_resource::compile("res/res.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("编译 Windows 资源失败（检查 windres / rc.exe 是否可用）");
}
