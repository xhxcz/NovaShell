//! 任务管理器：进程、性能曲线、启动项。
#![allow(dead_code)]

use crate::sys::{self, ProcessInfo};
use crate::theme::{self, ALIGN_LEFT, ALIGN_RIGHT, ALIGN_VCENTER};
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Instant;
use winapi::shared::windef::{HDC, HWND, POINT, RECT};
use winapi::um::winuser::GetClientRect;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_KEY_WOW: &str = "Software\\Wow6432Node\\Microsoft\\Windows\\CurrentVersion\\Run";

pub struct TaskMgr {
    window: nwg::Window,
    tab_buttons: Vec<nwg::Button>,
    pages: Vec<nwg::Frame>,
    // 进程
    lv: nwg::ListView,
    btn_kill: nwg::Button,
    btn_restart_explorer: nwg::Button,
    lbl_sum: nwg::Label,
    // 性能
    canvas: nwg::ExternCanvas,
    lbl_perf: nwg::Label,
    // 启动
    lv_start: nwg::ListView,
    btn_start_del: nwg::Button,
    btn_start_refresh: nwg::Button,
    lbl_start: nwg::Label,

    timer: nwg::AnimationTimer,
    pal: theme::Palette,
    f_small: theme::Font,
    f_bold: theme::Font,
    prev: RefCell<HashMap<u32, (u64, Instant)>>,
    cpu: RefCell<sys::CpuMeter>,
    cpu_hist: RefCell<VecDeque<f32>>,
    mem_hist: RefCell<VecDeque<f32>>,
    procs: RefCell<Vec<ProcessInfo>>,
    startups: RefCell<Vec<(usize, String, String)>>,
    tab: RefCell<usize>,
}

impl TaskMgr {
    pub fn build() -> TaskMgr {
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
            .size((1060, 700))
            .position((220, 120))
            .title("NovaShell 任务管理器")
            .flags(nwg::WindowFlags::MAIN_WINDOW | nwg::WindowFlags::RESIZABLE)
            .build(&mut window)
            .unwrap();

        let mut tab_buttons = Vec::new();
        for (i, t) in ["进程", "性能", "启动项"].iter().enumerate() {
            let mut b = nwg::Button::default();
            nwg::Button::builder()
                .text(t)
                .parent(&window)
                .position((14 + i as i32 * 104, 10))
                .size((100, 30))
                .build(&mut b)
                .unwrap();
            tab_buttons.push(b);
        }

        let mut pages = Vec::new();
        for _ in 0..3 {
            let mut f = nwg::Frame::default();
            nwg::Frame::builder()
                .parent(&window)
                .position((14, 48))
                .size((1020, 640))
                .build(&mut f)
                .unwrap();
            pages.push(f);
        }

        // ---- 进程页
        let mut lv = nwg::ListView::default();
        nwg::ListView::builder()
            .parent(&pages[0])
            .position((12, 12))
            .size((990, 520))
            .list_style(nwg::ListViewStyle::Detailed)
            .ex_flags(nwg::ListViewExFlags::FULL_ROW_SELECT)
            .build(&mut lv)
            .unwrap();
        let cols: [(i32, nwg::ListViewColumnFlags, &str); 6] = [
            (220, nwg::ListViewColumnFlags::LEFT, "名称"),
            (80, nwg::ListViewColumnFlags::RIGHT, "PID"),
            (90, nwg::ListViewColumnFlags::RIGHT, "CPU"),
            (110, nwg::ListViewColumnFlags::RIGHT, "内存"),
            (70, nwg::ListViewColumnFlags::RIGHT, "线程"),
            (380, nwg::ListViewColumnFlags::LEFT, "路径"),
        ];
        for (i, (w, fmt, t)) in cols.iter().enumerate() {
            lv.insert_column(nwg::InsertListViewColumn {
                index: Some(i as i32),
                fmt: Some(*fmt),
                width: Some(*w),
                text: Some(t.to_string()),
            });
        }

        let mut btn_kill = nwg::Button::default();
        nwg::Button::builder()
            .text("结束任务")
            .parent(&pages[0])
            .position((12, 548))
            .size((110, 34))
            .build(&mut btn_kill)
            .unwrap();
        let mut btn_restart_explorer = nwg::Button::default();
        nwg::Button::builder()
            .text("重启资源管理器")
            .parent(&pages[0])
            .position((130, 548))
            .size((140, 34))
            .build(&mut btn_restart_explorer)
            .unwrap();
        let mut lbl_sum = nwg::Label::default();
        nwg::Label::builder()
            .text("")
            .parent(&pages[0])
            .position((290, 556))
            .size((700, 24))
            .build(&mut lbl_sum)
            .unwrap();

        // ---- 性能页
        let mut canvas = nwg::ExternCanvas::default();
        nwg::ExternCanvas::builder()
            .parent(Some(&pages[1]))
            .position((12, 12))
            .size((600, 320))
            .build(&mut canvas)
            .unwrap();
        let mut lbl_perf = nwg::Label::default();
        nwg::Label::builder()
            .text("")
            .parent(&pages[1])
            .position((628, 12))
            .size((370, 400))
            .build(&mut lbl_perf)
            .unwrap();

        // ---- 启动页
        let mut lv_start = nwg::ListView::default();
        nwg::ListView::builder()
            .parent(&pages[2])
            .position((12, 12))
            .size((990, 500))
            .list_style(nwg::ListViewStyle::Detailed)
            .ex_flags(nwg::ListViewExFlags::FULL_ROW_SELECT)
            .build(&mut lv_start)
            .unwrap();
        let cols2: [(i32, nwg::ListViewColumnFlags, &str); 3] = [
            (180, nwg::ListViewColumnFlags::LEFT, "名称"),
            (160, nwg::ListViewColumnFlags::LEFT, "位置"),
            (640, nwg::ListViewColumnFlags::LEFT, "命令行"),
        ];
        for (i, (w, fmt, t)) in cols2.iter().enumerate() {
            lv_start.insert_column(nwg::InsertListViewColumn {
                index: Some(i as i32),
                fmt: Some(*fmt),
                width: Some(*w),
                text: Some(t.to_string()),
            });
        }
        let mut btn_start_del = nwg::Button::default();
        nwg::Button::builder()
            .text("删除启动项")
            .parent(&pages[2])
            .position((12, 522))
            .size((120, 34))
            .build(&mut btn_start_del)
            .unwrap();
        let mut btn_start_refresh = nwg::Button::default();
        nwg::Button::builder()
            .text("刷新")
            .parent(&pages[2])
            .position((140, 522))
            .size((90, 34))
            .build(&mut btn_start_refresh)
            .unwrap();
        let mut lbl_start = nwg::Label::default();
        nwg::Label::builder()
            .text("启动项来自注册表 Run 键，删除前请确认不是系统必要组件。")
            .parent(&pages[2])
            .position((244, 528))
            .size((740, 24))
            .build(&mut lbl_start)
            .unwrap();

        let mut timer = nwg::AnimationTimer::default();
        let _ = nwg::AnimationTimer::builder()
            .parent(&window)
            .interval(std::time::Duration::from_millis(1000))
            .active(true)
            .build(&mut timer);

        let app = TaskMgr {
            window,
            tab_buttons,
            pages,
            lv,
            btn_kill,
            btn_restart_explorer,
            lbl_sum,
            canvas,
            lbl_perf,
            lv_start,
            btn_start_del,
            btn_start_refresh,
            lbl_start,
            timer,
            pal,
            f_small: theme::make_font(13, false),
            f_bold: theme::make_font(15, true),
            prev: RefCell::new(HashMap::new()),
            cpu: RefCell::new(sys::CpuMeter::new()),
            cpu_hist: RefCell::new(VecDeque::new()),
            mem_hist: RefCell::new(VecDeque::new()),
            procs: RefCell::new(Vec::new()),
            startups: RefCell::new(Vec::new()),
            tab: RefCell::new(0),
        };
        app.set_tab(0);
        app.refresh_processes();
        app.refresh_startups();
        app
    }

    fn set_tab(&self, i: usize) {
        for (k, p) in self.pages.iter().enumerate() {
            p.set_visible(k == i);
        }
        *self.tab.borrow_mut() = i;
    }

    fn refresh_processes(&self) {
        let cores = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4);
        let prev = self.prev.borrow();
        let mut list = sys::list_processes(&prev, cores);
        drop(prev);
        list.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.mem_bytes.cmp(&a.mem_bytes))
        });

        let now = Instant::now();
        let mut map = HashMap::new();
        for p in &list {
            map.insert(p.pid, (p.ticks, now));
        }
        *self.prev.borrow_mut() = map;

        self.lv.clear();
        let mut total_mem = 0u64;
        for p in &list {
            total_mem += p.mem_bytes;
            self.lv.insert_items_row(
                None,
                &[
                    p.name.clone(),
                    p.pid.to_string(),
                    format!("{:.1}%", p.cpu_percent),
                    util::fmt_size(p.mem_bytes),
                    p.threads.to_string(),
                    p.path.clone(),
                ],
            );
        }
        let mem = sys::mem_info();
        self.lbl_sum.set_text(&format!(
            "{} 个进程  ·  进程总内存 {}  ·  物理内存 {:.1}/{:.1} GB（{:.0}%）",
            list.len(),
            util::fmt_size(total_mem),
            mem.used as f64 / 1073741824.0,
            mem.total as f64 / 1073741824.0,
            mem.percent
        ));
        *self.procs.borrow_mut() = list;
    }

    fn refresh_startups(&self) {
        let mut rows: Vec<(usize, String, String)> = Vec::new();
        for (root, key, label) in [
            (sys::HKCU, RUN_KEY, "HKCU\\Run"),
            (sys::HKLM, RUN_KEY, "HKLM\\Run"),
            (sys::HKLM, RUN_KEY_WOW, "HKLM\\Run(32)"),
        ] {
            for (name, cmd) in sys::reg_enum_values(root, key) {
                rows.push((root as usize * 1000 + rows.len(), format!("{}", name), format!("{}|{}", label, cmd)));
            }
        }
        self.lv_start.clear();
        for (_id, name, cmd) in &rows {
            let mut it = cmd.splitn(2, '|');
            let loc = it.next().unwrap_or("");
            let line = it.next().unwrap_or("");
            self.lv_start.insert_items_row(None, &[name.clone(), loc.to_string(), line.to_string()]);
        }
        self.lbl_start.set_text(&format!("共 {} 个注册表启动项。", rows.len()));
        *self.startups.borrow_mut() = rows;
    }

    fn delete_startup(&self) {
        if let Some(i) = self.lv_start.selected_item() {
            let rows = self.startups.borrow();
            if let Some((_id, name, cmd)) = rows.get(i) {
                let loc = cmd.split('|').next().unwrap_or("");
                let (root, key) = match loc {
                    "HKCU\\Run" => (sys::HKCU, RUN_KEY),
                    "HKLM\\Run" => (sys::HKLM, RUN_KEY),
                    _ => (sys::HKLM, RUN_KEY_WOW),
                };
                if util::confirm("删除启动项", &format!("从 {} 删除“{}”？", loc, name)) {
                    if !sys::reg_delete_value(root, key, name) {
                        util::error_box("删除失败", "没有权限修改该注册表项。");
                    }
                }
            }
        }
        self.refresh_startups();
    }

    fn kill_selected(&self) {
        if let Some(i) = self.lv.selected_item() {
            let procs = self.procs.borrow();
            if let Some(p) = procs.get(i) {
                if util::confirm("结束任务", &format!("结束 {} (PID {})？未保存的数据可能丢失。", p.name, p.pid)) {
                    if !sys::kill_process(p.pid) {
                        util::error_box("结束失败", "权限不足，或进程已经退出。");
                    }
                }
            }
        }
        self.refresh_processes();
    }

    fn paint_graph(&self, hdc: HDC) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        if let Some(h) = self.canvas.handle.hwnd() {
            unsafe {
                GetClientRect(h as HWND, &mut rc);
            }
        }
        let w = rc.right;
        let h = rc.bottom;
        theme::fill(hdc, 0, 0, w, h, self.pal.bg);

        // 网格
        for i in 0..=4 {
            let y = h * i / 4;
            theme::hline(hdc, 0, w, y, self.pal.bg3);
            theme::text(hdc, &format!("{}%", 100 - i * 25), 4, y + 1, 36, 16, self.pal.muted, &self.f_small, ALIGN_LEFT);
        }

        let cpu = self.cpu_hist.borrow();
        let mem = self.mem_hist.borrow();
        let n = cpu.len().max(1);
        let step = if n > 1 { w as f32 / (n as f32 - 1.0) } else { w as f32 };

        let mut pts: Vec<POINT> = Vec::with_capacity(cpu.len() + 2);
        for (i, v) in cpu.iter().enumerate() {
            let x = (i as f32 * step) as i32;
            let y = h - ((*v / 100.0) * h as f32) as i32;
            pts.push(POINT { x, y });
        }
        if pts.len() > 1 {
            unsafe {
                let pen = winapi::um::wingdi::CreatePen(2, 2, self.pal.accent.colorref());
                let old = winapi::um::wingdi::SelectObject(hdc, pen as _);
                winapi::um::wingdi::Polyline(hdc, pts.as_ptr(), pts.len() as i32);
                winapi::um::wingdi::DeleteObject(pen as _);
                winapi::um::wingdi::SelectObject(hdc, old);
            }
        }

        let mut mpts: Vec<POINT> = Vec::with_capacity(mem.len());
        for (i, v) in mem.iter().enumerate() {
            let x = (i as f32 * step) as i32;
            let y = h - ((*v / 100.0) * h as f32) as i32;
            mpts.push(POINT { x, y });
        }
        if mpts.len() > 1 {
            unsafe {
                let pen = winapi::um::wingdi::CreatePen(1, 1, self.pal.accent2.colorref());
                let old = winapi::um::wingdi::SelectObject(hdc, pen as _);
                winapi::um::wingdi::Polyline(hdc, mpts.as_ptr(), mpts.len() as i32);
                winapi::um::wingdi::DeleteObject(pen as _);
                winapi::um::wingdi::SelectObject(hdc, old);
            }
        }

        theme::text(hdc, "CPU（紫） 内存（青） · 最近 60 秒", 8, h - 22, 300, 18, self.pal.muted, &self.f_small, ALIGN_LEFT);
    }

    fn update_perf_labels(&self) {
        let cpu = self.cpu.borrow().usage;
        let mem = sys::mem_info();
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let up = sys::uptime_secs();
        let text = format!(
            "CPU 使用率：{:.0}%\n逻辑处理器：{}\n\n内存：{:.2} / {:.2} GB\n内存占用：{:.0}%\n\n系统运行时间：{} 小时 {} 分\n\n进程数：{}\n\n提示：\n· 曲线区域每秒刷新\n· 可在“进程”页结束占用高的程序\n· 数据来自 Windows 原生 API",
            cpu,
            cores,
            mem.used as f64 / 1073741824.0,
            mem.total as f64 / 1073741824.0,
            mem.percent,
            up / 3600,
            (up % 3600) / 60,
            self.procs.borrow().len()
        );
        self.lbl_perf.set_text(&text);
    }
}

pub fn run(_arg: Option<&str>) {
    if nwg::init().is_err() {
        return;
    }
    let app = Rc::new(TaskMgr::build());

    let win_handle = app.window.handle.clone();
    let handler = {
        let app = app.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, _data, handle| match evt {
            nwg::Event::OnWindowClose => nwg::stop_thread_dispatch(),
            nwg::Event::OnButtonClick => {
                if handle == app.btn_kill.handle {
                    app.kill_selected();
                } else if handle == app.btn_restart_explorer.handle {
                    if util::confirm("重启资源管理器", "会短暂隐藏桌面与任务栏，随后自动恢复。继续吗？") {
                        sys::restart_explorer();
                    }
                } else if handle == app.btn_start_del.handle {
                    app.delete_startup();
                } else if handle == app.btn_start_refresh.handle {
                    app.refresh_startups();
                } else {
                    for (i, b) in app.tab_buttons.iter().enumerate() {
                        if handle == b.handle {
                            app.set_tab(i);
                            return;
                        }
                    }
                }
            }
            nwg::Event::OnTimerTick => {
                if handle == app.timer.handle {
                    let usage = app.cpu.borrow_mut().sample();
                    {
                        let mut h = app.cpu_hist.borrow_mut();
                        h.push_back(usage);
                        while h.len() > 60 {
                            h.pop_front();
                        }
                    }
                    {
                        let mem = sys::mem_info();
                        let mut h = app.mem_hist.borrow_mut();
                        h.push_back(mem.percent);
                        while h.len() > 60 {
                            h.pop_front();
                        }
                    }
                    if *app.tab.borrow() == 0 {
                        app.refresh_processes();
                    } else if *app.tab.borrow() == 1 {
                        app.update_perf_labels();
                        if let Some(h) = app.canvas.handle.hwnd() {
                            unsafe {
                                winapi::um::winuser::InvalidateRect(h as HWND, std::ptr::null(), 0);
                            }
                        }
                    }
                }
            }
            nwg::Event::OnPaint => {
                if handle == app.canvas.handle {
                    if let nwg::EventData::OnPaint(p) = _data {
                        let ps = p.begin_paint();
                        app.paint_graph(ps.hdc);
                        p.end_paint(&ps);
                    }
                }
            }
            _ => {}
        })
    };

    app.window.set_visible(true);
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
}