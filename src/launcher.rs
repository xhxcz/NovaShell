//! NovaShell 控制中心：组件安装、接管、恢复、外观。
#![allow(dead_code)]

use crate::sys;
use crate::theme::{self, ALIGN_LEFT, ALIGN_RIGHT, ALIGN_VCENTER};
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::rc::Rc;

pub const MODULES: [(&str, &str); 8] = [
    ("topbar", "顶栏任务栏 (topbar)"),
    ("explorer", "标签式文件管理器 (explorer)"),
    ("search", "NTFS 全盘搜索 (search)"),
    ("taskmgr", "任务管理器 (taskmgr)"),
    ("clean", "磁盘清理 (clean)"),
    ("diskmap", "磁盘空间地图 (diskmap)"),
    ("photos", "图片查看器 (photos)"),
    ("settings", "设置中心 (settings)"),
];

pub struct Launcher {
    pub window: nwg::Window,
    pub f_title: theme::Font,
    pub f_sub: theme::Font,
    pub f_bold: theme::Font,
    pub pal: theme::Palette,
    pub cfg: Config,

    tab_buttons: Vec<nwg::Button>,
    pages: Vec<nwg::Frame>,

    quick: Vec<nwg::Button>,
    btn_all: nwg::Button,
    pub status: nwg::Label,

    comp_checks: Vec<nwg::CheckBox>,
    chk_autostart: nwg::CheckBox,
    btn_install: nwg::Button,
    btn_uninstall: nwg::Button,

    chk_hide_taskbar: nwg::CheckBox,
    chk_shell: nwg::CheckBox,
    btn_apply: nwg::Button,
    btn_restore: nwg::Button,

    btn_view_agreement: nwg::Button,
    agree_window: nwg::Window,
    agree_text: nwg::TextBox,
    agree_chk: nwg::CheckBox,
    agree_ok: nwg::Button,
    agree_cancel: nwg::Button,
    agree_font: nwg::Font,
    rp_timer: nwg::AnimationTimer,
    rp_rx: RefCell<Option<std::sync::mpsc::Receiver<Result<i64, String>>>>,

    cmb_theme: nwg::ComboBox<&'static str>,
    cmb_accent: nwg::ComboBox<&'static str>,
    chk_stats: nwg::CheckBox,
    btn_save: nwg::Button,
}

fn enabled_path() -> std::path::PathBuf {
    util::data_dir().join("enabled.txt")
}

fn load_enabled() -> Vec<String> {
    match std::fs::read_to_string(enabled_path()) {
        Ok(t) => t
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Err(_) => MODULES.iter().map(|m| m.0.to_string()).collect(),
    }
}

fn save_enabled(list: &[String]) {
    let _ = std::fs::write(enabled_path(), list.join(","));
}

impl Launcher {
    pub fn build() -> Launcher {
        let cfg = Config::load();
        let pal = theme::palette(&cfg);

        let mut ui_font = nwg::Font::default();
        if nwg::Font::builder()
            .family("Microsoft YaHei UI")
            .size(16)
            .build(&mut ui_font)
            .is_ok()
        {
            nwg::Font::set_global_default(Some(ui_font));
        }

        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .size((940, 660))
            .position((320, 160))
            .title("NovaShell 控制中心")
            .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX)
            .build(&mut window)
            .expect("window");

        let f_title = theme::make_font(32, true);
        let f_sub = theme::make_font(14, false);
        let f_bold = theme::make_font(15, true);

        // ---- 顶部标签按钮
        let mut tab_buttons = Vec::new();
        let tabs = ["总览", "组件", "接管与恢复", "外观"];
        for (i, t) in tabs.iter().enumerate() {
            let mut b = nwg::Button::default();
            nwg::Button::builder()
                .text(t)
                .parent(&window)
                .position((24 + (i as i32) * 112, 92))
                .size((108, 32))
                .build(&mut b)
                .unwrap();
            tab_buttons.push(b);
        }

        // ---- 页面
        let mut pages = Vec::new();
        for _ in 0..4 {
            let mut f = nwg::Frame::default();
            nwg::Frame::builder()
                .parent(&window)
                .position((24, 132))
                .size((892, 480))
                .build(&mut f)
                .unwrap();
            pages.push(f);
        }

        // ---- 总览页
        let mut quick = Vec::new();
        let quick_defs = [
            ("topbar", "顶栏任务栏"),
            ("explorer", "文件管理器"),
            ("search", "快速搜索"),
            ("taskmgr", "任务管理器"),
            ("clean", "磁盘清理"),
            ("diskmap", "空间地图"),
            ("photos", "图片查看"),
        ];
        for (i, (_m, label)) in quick_defs.iter().enumerate() {
            let col = (i % 3) as i32;
            let row = (i / 3) as i32;
            let mut b = nwg::Button::default();
            nwg::Button::builder()
                .text(label)
                .parent(&pages[0])
                .position((20 + col * 210, 18 + row * 70))
                .size((196, 58))
                .build(&mut b)
                .unwrap();
            quick.push(b);
        }
        let mut btn_all = nwg::Button::default();
        nwg::Button::builder()
            .text("一键启动全部组件")
            .parent(&pages[0])
            .position((20, 232))
            .size((404, 38))
            .build(&mut btn_all)
            .unwrap();

        let mut status = nwg::Label::default();
        nwg::Label::builder()
            .text("就绪")
            .parent(&pages[0])
            .position((20, 286))
            .size((840, 160))
            .build(&mut status)
            .unwrap();

        // ---- 组件页
        let mut comp_checks = Vec::new();
        let enabled = load_enabled();
        for (i, (m, label)) in MODULES.iter().enumerate() {
            let mut c = nwg::CheckBox::default();
            nwg::CheckBox::builder()
                .text(label)
                .parent(&pages[1])
                .position((20, 10 + i as i32 * 33))
                .size((430, 28))
                .check_state(if enabled.iter().any(|e| e == m) { nwg::CheckBoxState::Checked } else { nwg::CheckBoxState::Unchecked })
                .build(&mut c)
                .unwrap();
            comp_checks.push(c);
        }
        let mut chk_autostart = nwg::CheckBox::default();
        nwg::CheckBox::builder()
            .text("开机自动启动顶栏")
            .parent(&pages[1])
            .position((20, 288))
            .size((430, 28))
            .check_state(if cfg.autostart { nwg::CheckBoxState::Checked } else { nwg::CheckBoxState::Unchecked })
            .build(&mut chk_autostart)
            .unwrap();

        let mut btn_install = nwg::Button::default();
        nwg::Button::builder()
            .text("安装到本机（自动创建还原点）")
            .parent(&pages[1])
            .position((500, 12))
            .size((340, 38))
            .build(&mut btn_install)
            .unwrap();
        let mut btn_uninstall = nwg::Button::default();
        nwg::Button::builder()
            .text("卸载 / 清理")
            .parent(&pages[1])
            .position((500, 58))
            .size((340, 38))
            .build(&mut btn_uninstall)
            .unwrap();
        let mut btn_view_agreement = nwg::Button::default();
        nwg::Button::builder()
            .text("查看用户协议 / 免责声明")
            .parent(&pages[1])
            .position((500, 236))
            .size((340, 34))
            .build(&mut btn_view_agreement)
            .unwrap();
        let mut lbl_install = nwg::Label::default();
        nwg::Label::builder()
            .text("安装只会把 NovaShell.exe 复制到用户目录并写入开机项，\n不依赖 .NET / Electron，随时可以卸载。\n安装前会自动创建系统还原点（需管理员权限）。")
            .parent(&pages[1])
            .position((500, 108))
            .size((370, 116))
            .build(&mut lbl_install)
            .unwrap();

        // ---- 接管页
        let mut chk_hide_taskbar = nwg::CheckBox::default();
        nwg::CheckBox::builder()
            .text("接管任务栏：隐藏系统任务栏并常驻 NovaShell 顶栏（可恢复）")
            .parent(&pages[2])
            .position((20, 18))
            .size((700, 28))
            .check_state(if cfg.hide_system_taskbar { nwg::CheckBoxState::Checked } else { nwg::CheckBoxState::Unchecked })
            .build(&mut chk_hide_taskbar)
            .unwrap();

        let mut chk_shell = nwg::CheckBox::default();
        nwg::CheckBox::builder()
            .text("进阶：用 NovaShell 顶栏替换 Winlogon Shell（需要管理员）")
            .parent(&pages[2])
            .position((20, 54))
            .size((700, 28))
            .check_state(if cfg.shell_replace { nwg::CheckBoxState::Checked } else { nwg::CheckBoxState::Unchecked })
            .build(&mut chk_shell)
            .unwrap();

        let mut btn_apply = nwg::Button::default();
        nwg::Button::builder()
            .text("应用接管")
            .parent(&pages[2])
            .position((20, 104))
            .size((150, 38))
            .build(&mut btn_apply)
            .unwrap();
        let mut btn_restore = nwg::Button::default();
        nwg::Button::builder()
            .text("一键恢复系统")
            .parent(&pages[2])
            .position((182, 104))
            .size((150, 38))
            .build(&mut btn_restore)
            .unwrap();

        let mut lbl_warn = nwg::Label::default();
        nwg::Label::builder()
            .text(concat!(
                "说明：\n",
                "1) 普通接管只隐藏系统任务栏，不改动系统文件，随时可点“一键恢复系统”还原。\n",
                "2) 进阶接管会写入 HKLM\\...\\Winlogon\\Shell，原始值自动备份到数据目录。\n",
                "3) 如果桌面异常：Ctrl+Alt+Del → 任务管理器 → 运行 explorer.exe，再回来恢复。"
            ))
            .parent(&pages[2])
            .position((20, 160))
            .size((840, 240))
            .build(&mut lbl_warn)
            .unwrap();

        // ---- 外观页
        let mut cmb_theme = nwg::ComboBox::default();
        nwg::ComboBox::builder()
            .collection(vec!["深色", "浅色"])
            .selected_index(Some(if cfg.theme == "light" { 1 } else { 0 }))
            .parent(&pages[3])
            .position((20, 20))
            .size((180, 220))
            .build(&mut cmb_theme)
            .unwrap();
        let mut cmb_accent = nwg::ComboBox::default();
        nwg::ComboBox::builder()
            .collection(vec!["紫罗兰", "青蓝", "翠绿", "琥珀"])
            .selected_index(Some(match cfg.accent.as_str() {
                "cyan" => 1,
                "green" => 2,
                "amber" => 3,
                _ => 0,
            }))
            .parent(&pages[3])
            .position((220, 20))
            .size((180, 220))
            .build(&mut cmb_accent)
            .unwrap();
        let mut chk_stats = nwg::CheckBox::default();
        nwg::CheckBox::builder()
            .text("顶栏显示 CPU / 内存实时数据")
            .parent(&pages[3])
            .position((20, 60))
            .size((420, 28))
            .check_state(if cfg.topbar_show_stats { nwg::CheckBoxState::Checked } else { nwg::CheckBoxState::Unchecked })
            .build(&mut chk_stats)
            .unwrap();
        let mut btn_save = nwg::Button::default();
        nwg::Button::builder()
            .text("保存设置")
            .parent(&pages[3])
            .position((20, 100))
            .size((150, 36))
            .build(&mut btn_save)
            .unwrap();


        // ---- 用户协议窗口（安装前必读）
        let agree_txt = agreement_text();
        let _ = std::fs::write(util::data_dir().join("用户协议.txt"), &agree_txt);

        let mut agree_window = nwg::Window::default();
        nwg::Window::builder()
            .size((780, 660))
            .position((300, 110))
            .title("NovaShell 用户协议与免责声明 — 安装前必读")
            .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX)
            .build(&mut agree_window)
            .unwrap();

        let mut agree_font = nwg::Font::default();
        let _ = nwg::Font::builder()
            .family("Microsoft YaHei UI")
            .size(13)
            .build(&mut agree_font);

        let mut agree_text = nwg::TextBox::default();
        nwg::TextBox::builder()
            .text(&agree_txt.replace('\n', "\r\n"))
            .parent(&agree_window)
            .position((16, 14))
            .size((736, 472))
            .flags(nwg::TextBoxFlags::VISIBLE | nwg::TextBoxFlags::VSCROLL | nwg::TextBoxFlags::AUTOVSCROLL)
            .readonly(true)
            .font(Some(&agree_font))
            .build(&mut agree_text)
            .unwrap();

        let mut agree_chk = nwg::CheckBox::default();
        nwg::CheckBox::builder()
            .text("我已阅读并理解上述全部条款，自愿接受并自行承担全部使用风险")
            .parent(&agree_window)
            .position((16, 494))
            .size((736, 26))
            .check_state(nwg::CheckBoxState::Unchecked)
            .build(&mut agree_chk)
            .unwrap();

        let mut agree_ok = nwg::Button::default();
        nwg::Button::builder()
            .text("同意并继续安装")
            .parent(&agree_window)
            .position((16, 528))
            .size((220, 40))
            .enabled(false)
            .build(&mut agree_ok)
            .unwrap();
        let mut agree_cancel = nwg::Button::default();
        nwg::Button::builder()
            .text("取消")
            .parent(&agree_window)
            .position((248, 528))
            .size((120, 40))
            .build(&mut agree_cancel)
            .unwrap();

        let mut agree_note = nwg::Label::default();
        nwg::Label::builder()
            .text("安装前会自动创建系统还原点（名称：NovaShell 安装前自动创建），需要管理员权限与“系统保护”开启。\n协议全文同样保存于：%LOCALAPPDATA%\\NovaShell\\用户协议.txt")
            .parent(&agree_window)
            .position((16, 576))
            .size((740, 46))
            .build(&mut agree_note)
            .unwrap();

        let mut rp_timer = nwg::AnimationTimer::default();
        let _ = nwg::AnimationTimer::builder()
            .parent(&window)
            .interval(std::time::Duration::from_millis(250))
            .active(false)
            .build(&mut rp_timer);

        let launcher = Launcher {
            window,
            f_title,
            f_sub,
            f_bold,
            pal,
            cfg,
            tab_buttons,
            pages,
            quick,
            btn_all,
            status,
            comp_checks,
            chk_autostart,
            btn_install,
            btn_uninstall,
            chk_hide_taskbar,
            chk_shell,
            btn_apply,
            btn_restore,
            btn_view_agreement,
            agree_window,
            agree_text,
            agree_chk,
            agree_ok,
            agree_cancel,
            agree_font,
            rp_timer,
            rp_rx: RefCell::new(None),
            cmb_theme,
            cmb_accent,
            chk_stats,
            btn_save,
        };
        launcher.set_page(0);
        launcher
    }

    fn set_page(&self, index: usize) {
        for (i, p) in self.pages.iter().enumerate() {
            p.set_visible(i == index);
        }
    }

    fn refresh_status(&self) {
        let cfg = Config::load();
        let mut lines = Vec::new();
        lines.push(format!("版本 {}  ·  原生 Ruster 支持 64 位 Windows 10/11", util::APP_VERSION));
        lines.push(if util::is_elevated() {
            "权限：管理员 —— 可以使用 NTFS MFT 秒级搜索与进阶接管".to_string()
        } else {
            "权限：普通用户 —— 搜索使用并行目录遍历（管理员可开启 MFT 模式）".to_string()
        });
        lines.push(format!(
            "系统任务栏：{}",
            if cfg.hide_system_taskbar {
                "已由 NovaShell 接管（可在“接管与恢复”还原）"
            } else {
                "系统原生"
            }
        ));
        lines.push(format!("Winlogon Shell：{}", sys::shell_get()));
        let mem = sys::mem_info();
        lines.push(format!(
            "内存 {:.1} / {:.1} GB 已用，{} 个逻辑核心",
            mem.used as f64 / 1073741824.0,
            mem.total as f64 / 1073741824.0,
            num_cpus()
        ));
        self.status.set_text(&lines.join("\n"));
    }

    fn persist_components(&self) {
        let mut list = Vec::new();
        for (i, c) in self.comp_checks.iter().enumerate() {
            if c.check_state() == nwg::CheckBoxState::Checked {
                list.push(MODULES[i].0.to_string());
            }
        }
        save_enabled(&list);
    }

    fn launch(&self, mode: &str) {
        util::spawn_mode(mode, None);
    }

    fn selected_components(&self) -> Vec<String> {
        let mut list = Vec::new();
        for (i, c) in self.comp_checks.iter().enumerate() {
            if c.check_state() == nwg::CheckBoxState::Checked {
                list.push(MODULES[i].0.to_string());
            }
        }
        list
    }
}

fn num_cpus() -> u32 {
    std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1)
}

// ---------------------------------------------------------------- 自绘

fn paint_chrome(app: &Launcher, hdc: winapi::shared::windef::HDC) {
    use winapi::um::winuser::GetClientRect;
    let mut rc: winapi::shared::windef::RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(app.window.handle.hwnd().unwrap() as _, &mut rc);
    }
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;

    // 整窗背景
    theme::fill(hdc, 0, 0, w, h, app.pal.bg2);

    // 顶部横幅
    theme::fill(hdc, 0, 0, w, 80, app.pal.bg);
    theme::fill(hdc, 0, 78, w, 2, app.pal.border);
    // 强调色方块
    theme::round_rect(hdc, 24, 22, 36, 36, 10, app.pal.accent);
    theme::text(hdc, "N", 24, 22, 36, 36, theme::rgb(255, 255, 255), &app.f_title, theme::ALIGN_CENTER | ALIGN_VCENTER);
    theme::text(hdc, "NovaShell", 72, 14, 300, 34, app.pal.text, &app.f_title, ALIGN_LEFT | ALIGN_VCENTER);
    theme::text(
        hdc,
        "更轻、更快的 Windows 外壳套件 · Rust 原生实现",
        74,
        48,
        520,
        20,
        app.pal.muted,
        &app.f_sub,
        ALIGN_LEFT | ALIGN_VCENTER,
    );

    let ver = format!("v{}", util::APP_VERSION);
    theme::text(hdc, &ver, w - 160, 22, 130, 20, app.pal.muted, &app.f_sub, ALIGN_RIGHT | ALIGN_VCENTER);
    let admin = if util::is_elevated() { "管理员" } else { "标准用户" };
    theme::text(hdc, admin, w - 160, 44, 130, 20, app.pal.accent, &app.f_sub, ALIGN_RIGHT | ALIGN_VCENTER);

    // 底部状态条
    theme::fill(hdc, 0, h - 6, w, 6, app.pal.bg);
}

// ---------------------------------------------------------------- 动作

// ---------------------------------------------------------------- 用户协议

fn agreement_text() -> String {
    [
        "NovaShell（诺瓦桌面）用户协议与免责声明",
        "版本 1.0  ·  更新日期：2026-12-11",
        "",
        "一、接受条款",
        "安装、运行或以任何方式使用 NovaShell（以下简称“本软件”），即表示你已阅读、理解并完全接受本协议的全部条款。若不同意，请关闭本窗口并立即删除本软件。",
        "",
        "二、安装前自动创建系统还原点",
        "1. 为降低风险，本软件在正式安装前会【自动尝试创建一个系统还原点】，名称为“NovaShell 安装前自动创建”。",
        "2. 创建还原点需要：以管理员身份运行本软件，且 Windows“系统保护”处于开启状态。",
        "3. 若系统保护已关闭、被组策略/精简系统禁用、24 小时内已创建过还原点或权限不足，创建会失败。此时本软件会明确提示失败原因，是否继续安装由你自行决定。",
        "4. 还原点由 Windows 自身创建与管理，能否成功回滚取决于当时的系统状态，本软件不对回滚结果作出任何保证。",
        "",
        "三、风险自负与免责（重要，请务必阅读）",
        "1. 本软件按“现状”（AS IS）提供，不附带任何明示或暗示的担保，包括但不限于适销性、特定用途适用性与不侵权担保。",
        "2. 使用本软件所造成的任何直接或间接损失——包括但不限于【文件或数据丢失】、文件损坏、磁盘内容被误清理、系统无法启动、蓝屏、登录后无桌面、工作中断、业务损失、硬件损耗——均由使用者自行承担，与本软件作者、贡献者及分发者无关。",
        "3. 请特别注意以下操作：",
        "   ·「磁盘清理」会永久删除所选位置的缓存与临时文件，删除后不进入回收站，不可恢复；",
        "   ·「文件管理器」的删除默认送入回收站，但清空回收站后同样不可恢复；",
        "   ·「替换 Winlogon Shell」会修改系统登录外壳设置，可能导致登录后没有桌面（可用“一键恢复系统”或 explorer.exe 修复）；",
        "   ·「任务管理器」结束进程可能造成未保存的工作丢失；",
        "   ·「磁盘空间地图」只读不写，不会删除文件。",
        "4. 请在操作前自行备份重要数据。因未备份而产生的任何损失，本软件不承担责任。",
        "",
        "四、权限与隐私",
        "1. 本软件仅在需要时请求管理员权限（创建还原点、接管系统外壳、清理系统目录、NTFS MFT 搜索）。",
        "2. 本软件不联网、不上传任何文件或使用数据、不含遥测与广告；所有配置仅保存在本机 %LOCALAPPDATA%\\NovaShell\\ 目录。",
        "3. 本软件会读写以下注册表项：开机自启（HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run）；Winlogon Shell（仅在你主动勾选并二次确认时写入，且写入前会把原值备份到 winlogon_shell_backup.txt）。",
        "",
        "五、可逆与恢复",
        "1. 控制中心的「一键恢复系统」会：还原 Shell 原值、恢复系统任务栏、结束所有 NovaShell 进程并启动 explorer.exe。",
        "2. 卸载会移除安装目录中的程序文件与开机自启项；配置与日志会保留以便排查问题，可手动删除 %LOCALAPPDATA%\\NovaShell\\。",
        "",
        "六、其他",
        "0. 本软件作者：xhxcz（邮箱 cuhan2026@163.com）。使用前如有疑问，请先联系作者或放弃使用。",
        "1. 本软件以 MIT OR Apache-2.0 许可发布，可自由使用、修改与再分发。",
        "2. 本协议如与当地法律法规冲突，以法律法规为准，其余条款继续有效。",
        "3. 你点击「同意并继续安装」，即代表已完整阅读并理解上述内容，并同意自行承担全部使用风险。",
    ]
    .join("\n")
}

// ---------------------------------------------------------------- 安装（含还原点）

fn open_agreement(app: &Launcher) {
    app.agree_chk.set_check_state(nwg::CheckBoxState::Unchecked);
    app.agree_ok.set_enabled(false);
    app.agree_window.set_visible(true);
    app.agree_window.set_focus();
}

fn poll_restore_point(app: &Launcher) {
    let res: Option<Result<i64, String>> = {
        let rx = app.rp_rx.borrow();
        match rx.as_ref() {
            Some(r) => match r.try_recv() {
                Ok(v) => Some(v),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(Err("后台线程异常退出".to_string()))
                }
            },
            None => None,
        }
    };
    let Some(res) = res else { return };
    *app.rp_rx.borrow_mut() = None;
    app.rp_timer.stop();
    app.btn_install.set_enabled(true);
    app.btn_uninstall.set_enabled(true);
    match res {
        Ok(seq) => {
            app.status.set_text("系统还原点已创建，正在安装…");
            util::message(
                "还原点已创建",
                &format!(
                    "已成功创建系统还原点「NovaShell 安装前自动创建」（序号 {}）。\n\n接下来开始安装。",
                    seq
                ),
            );
            do_install(app);
        }
        Err(e) => {
            app.status.set_text(&format!("还原点创建失败：{}", e));
            if util::confirm(
                "还原点创建失败",
                &format!(
                    "原因：{}\n\n常见原因：系统保护未开启、被组策略禁用、24 小时内已创建过还原点、或不是以管理员身份运行。\n\n是否仍要继续安装？继续安装意味着你接受无还原点可回滚的风险（责任自负）。",
                    e
                ),
            ) {
                do_install(app);
            }
        }
    }
}

fn start_install(app: &Launcher) {
    if app.rp_rx.borrow().is_some() {
        return;
    }
    if !util::is_elevated() {
        if util::confirm(
            "创建还原点需要管理员权限",
            "安装前会自动创建系统还原点，这需要管理员权限。\n\n「是」：以管理员身份重新启动 NovaShell，重启后再点一次安装，即可自动创建还原点。\n「否」：跳过还原点，直接安装（风险自负）。",
        ) {
            util::relaunch_as_admin("settings");
            return;
        }
        if !util::confirm(
            "跳过还原点",
            "将不创建系统还原点直接安装。\n\n若之后出现文件丢失、系统异常等问题，由你自行承担，与本软件无关。是否继续？",
        ) {
            return;
        }
        do_install(app);
        return;
    }

    let (tx, rx) = std::sync::mpsc::channel();
    *app.rp_rx.borrow_mut() = Some(rx);
    app.btn_install.set_enabled(false);
    app.btn_uninstall.set_enabled(false);
    app.status
        .set_text("正在创建系统还原点，请稍候（约 10–60 秒，期间请勿关闭本窗口）…");
    std::thread::spawn(move || {
        let r = sys::create_restore_point("NovaShell 安装前自动创建");
        let _ = tx.send(r);
    });
    app.rp_timer.start();
}

fn do_install(app: &Launcher) {
    let exe = util::exe_path();
    let target = util::installed_exe();
    let _ = std::fs::create_dir_all(util::data_dir());
    let same = exe.to_string_lossy().eq_ignore_ascii_case(&target.to_string_lossy());
    if !same {
        if std::fs::copy(&exe, &target).is_err() {
            util::error_box("安装失败", "无法复制程序到用户目录，请检查权限。");
            return;
        }
    }

    let mut cfg = Config::load();
    cfg.install_dir_ready = true;
    cfg.autostart = app.chk_autostart.check_state() == nwg::CheckBoxState::Checked;
    cfg.save();

    sys::autostart_set(&target, cfg.autostart);
    app.persist_components();
    util::log("install ok");

    let list = app.selected_components();
    util::message(
        "安装完成",
        &format!(
            "程序位置：{}\n开机自启：{}\n启用组件：{} 个\n\n系统还原点：NovaShell 安装前自动创建（可在“系统还原”中回滚）\n\n现在可以从“总览”直接启动各组件。",
            target.display(),
            if cfg.autostart { "已开启" } else { "未开启" },
            list.len()
        ),
    );
    app.refresh_status();
}

fn uninstall(app: &Launcher) {
    if !util::confirm(
        "卸载 NovaShell",
        "将关闭自启、还原系统任务栏与 Shell，并删除安装目录中的程序文件。\n配置与日志会保留，方便排查问题。是否继续？",
    ) {
        return;
    }
    sys::autostart_set(&util::installed_exe(), false);
    sys::set_system_taskbar_visible(true);
    let backup = util::data_dir().join("winlogon_shell_backup.txt");
    if backup.exists() {
        let orig = std::fs::read_to_string(&backup).unwrap_or_else(|_| "explorer.exe".into());
        if sys::shell_set(orig.trim()) {
            let _ = std::fs::remove_file(&backup);
        }
    }
    let mut cfg = Config::load();
    cfg.autostart = false;
    cfg.hide_system_taskbar = false;
    cfg.shell_replace = false;
    cfg.save();
    app.chk_autostart.set_check_state(nwg::CheckBoxState::Unchecked);
    app.chk_hide_taskbar.set_check_state(nwg::CheckBoxState::Unchecked);
    app.chk_shell.set_check_state(nwg::CheckBoxState::Unchecked);

    let target = util::installed_exe();
    if target.exists() && !target.to_string_lossy().eq_ignore_ascii_case(&util::exe_path().to_string_lossy()) {
        let _ = std::fs::remove_file(&target);
    }
    util::message("已卸载", "NovaShell 已卸载，系统任务栏已恢复。");
    app.refresh_status();
}

fn apply_takeover(app: &Launcher) {
    let mut cfg = Config::load();
    let hide = app.chk_hide_taskbar.check_state() == nwg::CheckBoxState::Checked;
    let shell = app.chk_shell.check_state() == nwg::CheckBoxState::Checked;

    if shell && !util::is_elevated() {
        if util::confirm(
            "需要管理员权限",
            "替换 Winlogon Shell 需要管理员权限。\n是否以管理员身份重新打开控制中心？",
        ) {
            util::relaunch_as_admin("settings");
        }
        return;
    }

    if shell {
        if !util::confirm(
            "高风险操作",
            "把 Shell 改成 NovaShell 后，登录时不会自动启动资源管理器。\n如果 NovaShell 顶栏出现异常，桌面可能没有任务栏。\n\n原始值会自动备份，可在“一键恢复系统”还原。继续吗？",
        ) {
            return;
        }
        let exe = util::installed_exe();
        let exe = if exe.exists() { exe } else { util::exe_path() };
        let cmd = format!("\"{}\" topbar", exe.display());
        if !sys::shell_set(&cmd) {
            util::error_box("写入失败", "无法写入 Winlogon Shell，请确认已用管理员身份运行。");
            return;
        }
        cfg.shell_replace = true;
    } else if cfg.shell_replace {
        let backup = util::data_dir().join("winlogon_shell_backup.txt");
        let orig = std::fs::read_to_string(&backup).unwrap_or_else(|_| "explorer.exe".into());
        sys::shell_set(orig.trim());
        cfg.shell_replace = false;
    }

    cfg.hide_system_taskbar = hide;
    cfg.save();

    if hide {
        util::spawn_mode("topbar", None);
        // 给顶栏一点启动时间后再隐藏系统任务栏
        std::thread::sleep(std::time::Duration::from_millis(600));
        sys::set_system_taskbar_visible(false);
    } else {
        sys::set_system_taskbar_visible(true);
    }

    util::message("接管已更新", "设置已保存。如果桌面异常，可使用“一键恢复系统”。");
    app.refresh_status();
}

fn restore_system(app: &Launcher) {
    if !util::confirm(
        "恢复系统",
        "将恢复系统任务栏、还原 Winlogon Shell，并结束 NovaShell 常驻进程。继续吗？",
    ) {
        return;
    }
    let backup = util::data_dir().join("winlogon_shell_backup.txt");
    if backup.exists() {
        let orig = std::fs::read_to_string(&backup).unwrap_or_else(|_| "explorer.exe".into());
        sys::shell_set(orig.trim());
        let _ = std::fs::remove_file(&backup);
    } else if Config::load().shell_replace {
        sys::shell_set("explorer.exe");
    }
    sys::set_system_taskbar_visible(true);

    let mut cfg = Config::load();
    cfg.hide_system_taskbar = false;
    cfg.shell_replace = false;
    cfg.save();

    // 结束其它 NovaShell 进程（顶栏/其它窗口）
    let me = std::process::id();
    for p in sys::list_processes(&Default::default(), 1) {
        if p.pid != me && p.name.eq_ignore_ascii_case("NovaShell.exe") {
            sys::kill_process(p.pid);
        }
    }
    // 确保 explorer 在跑
    let _ = std::process::Command::new("explorer.exe").spawn();

    app.chk_hide_taskbar.set_check_state(nwg::CheckBoxState::Unchecked);
    app.chk_shell.set_check_state(nwg::CheckBoxState::Unchecked);
    util::message("已恢复", "系统任务栏与 Shell 已还原。");
    app.refresh_status();
}

fn save_appearance(app: &Launcher) {
    let mut cfg = Config::load();
    cfg.theme = match app.cmb_theme.selection() {
        Some(1) => "light".into(),
        _ => "dark".into(),
    };
    cfg.accent = match app.cmb_accent.selection() {
        Some(1) => "cyan".into(),
        Some(2) => "green".into(),
        Some(3) => "amber".into(),
        _ => "violet".into(),
    };
    cfg.topbar_show_stats = app.chk_stats.check_state() == nwg::CheckBoxState::Checked;
    cfg.save();
    util::message("已保存", "外观设置已保存，重新打开顶栏或窗口后生效。");
}

// ---------------------------------------------------------------- 入口

pub fn run() {
    if nwg::init().is_err() {
        return;
    }
    let app = Rc::new(Launcher::build());
    app.refresh_status();

    let win_handle = app.window.handle.clone();
    let handler = {
        let app = app.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, evt_data, handle| {
            match evt {
                nwg::Event::OnWindowClose => nwg::stop_thread_dispatch(),
                nwg::Event::OnButtonClick => {
                    for (i, b) in app.tab_buttons.iter().enumerate() {
                        if handle == b.handle {
                            app.set_page(i);
                            return;
                        }
                    }
                    for (i, b) in app.quick.iter().enumerate() {
                        if handle == b.handle {
                            let mode = [
                                "topbar", "explorer", "search", "taskmgr", "clean", "diskmap", "photos",
                            ][i];
                            app.launch(mode);
                            return;
                        }
                    }
                    if handle == app.btn_all.handle {
                        for mode in ["topbar", "explorer", "search", "taskmgr", "clean", "diskmap", "photos"] {
                            app.launch(mode);
                        }
                    } else if handle == app.btn_install.handle {
                        open_agreement(app.as_ref());
                    } else if handle == app.btn_view_agreement.handle {
                        open_agreement(app.as_ref());
                    } else if handle == app.btn_uninstall.handle {
                        uninstall(app.as_ref());
                    } else if handle == app.btn_apply.handle {
                        apply_takeover(app.as_ref());
                    } else if handle == app.btn_restore.handle {
                        restore_system(app.as_ref());
                    } else if handle == app.btn_save.handle {
                        save_appearance(app.as_ref());
                    }
                }
                nwg::Event::OnPaint => {
                    if let nwg::EventData::OnPaint(data) = evt_data {
                        let ps = data.begin_paint();
                        paint_chrome(app.as_ref(), ps.hdc);
                        data.end_paint(&ps);
                    }
                }
                nwg::Event::OnTimerTick => {
                    if handle == app.rp_timer.handle {
                        poll_restore_point(app.as_ref());
                    }
                }
                _ => {}
            }
        })
    };

    // 阻止默认背景擦除，避免自绘闪烁
    let erase = nwg::bind_raw_event_handler(&app.window.handle, 0x4E57_0001, |_h, msg, _w, _l| {
        if msg == 0x0014 {
            Some(1)
        } else {
            None
        }
    })
    .ok();

    let agree_handler = {
        let app = app.clone();
        let agree_h = app.agree_window.handle.clone();
        nwg::full_bind_event_handler(&agree_h, move |evt, _data, handle| match evt {
            nwg::Event::OnWindowClose => {
                app.agree_window.set_visible(false);
            }
            nwg::Event::OnButtonClick => {
                if handle == app.agree_chk.handle {
                    let ok = app.agree_chk.check_state() == nwg::CheckBoxState::Checked;
                    app.agree_ok.set_enabled(ok);
                } else if handle == app.agree_ok.handle {
                    app.agree_window.set_visible(false);
                    start_install(app.as_ref());
                } else if handle == app.agree_cancel.handle {
                    app.agree_window.set_visible(false);
                }
            }
            _ => {}
        })
    };

    app.window.set_visible(true);
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    nwg::unbind_event_handler(&agree_handler);
    if let Some(e) = erase {
        nwg::unbind_raw_event_handler(&e);
    }
}