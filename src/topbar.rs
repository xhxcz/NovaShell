//! 顶栏任务栏：开始菜单、运行中窗口、时钟、CPU/内存监控。
#![allow(dead_code)]

use crate::sys;
use crate::theme::{self, ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, ALIGN_VCENTER};
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::rc::Rc;
use winapi::shared::windef::{HDC, HWND, RECT};
use winapi::um::winuser::*;

const BAR_H: i32 = 42;

#[derive(Clone, PartialEq)]
enum Action {
    Start,
    Task(isize),
    Settings,
    Clock,
}

struct Hit {
    r: RECT,
    a: Action,
}

#[derive(Clone)]
struct TaskItem {
    hwnd: isize,
    title: String,
}

pub struct TopBar {
    pub window: nwg::Window,
    pub timer: nwg::AnimationTimer,
    pal: theme::Palette,
    f_ui: theme::Font,
    f_bold: theme::Font,
    f_small: theme::Font,
    cpu: RefCell<sys::CpuMeter>,
    tasks: RefCell<Vec<TaskItem>>,
    hits: RefCell<Vec<Hit>>,
    hover: RefCell<Option<usize>>,
    show_stats: bool,
    tick: RefCell<u32>,
    start_menu: RefCell<Option<Rc<StartMenu>>>,
    start_handler: RefCell<Option<nwg::EventHandler>>,
}

fn screen_width() -> i32 {
    unsafe { GetSystemMetrics(SM_CXSCREEN) }
}

fn enum_windows() -> Vec<TaskItem> {
    use winapi::um::winuser::{EnumWindows, GetWindowLongW, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW};
    static mut OUT: Option<Vec<TaskItem>> = None;
    unsafe extern "system" fn cb(hwnd: HWND, _l: isize) -> i32 {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW != 0 {
            return 1;
        }
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 512);
        if len <= 0 {
            return 1;
        }
        let title = util::from_wide(&buf[..len as usize]);
        if title.is_empty() || title == "Program Manager" || title.contains("NovaShell") {
            return 1;
        }
        if let Some(out) = (&mut *std::ptr::addr_of_mut!(OUT)).as_mut() {
            out.push(TaskItem { hwnd: hwnd as isize, title });
        }
        1
    }
    let mut list: Vec<TaskItem> = Vec::new();
    unsafe {
        OUT = Some(list);
        EnumWindows(Some(cb), 0);
        list = OUT.take().unwrap_or_default();
    }
    list
}

impl TopBar {
    pub fn build() -> TopBar {
        let cfg = Config::load();
        let pal = theme::palette(&cfg);
        let sw = screen_width();

        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .size((sw, BAR_H))
            .position((0, 0))
            .title("NovaShell 顶栏")
            .flags(nwg::WindowFlags::POPUP | nwg::WindowFlags::VISIBLE)
            .build(&mut window)
            .expect("topbar window");

        unsafe {
            SetWindowPos(
                window.handle.hwnd().unwrap() as HWND,
                HWND_TOPMOST,
                0,
                0,
                sw,
                BAR_H,
                SWP_SHOWWINDOW,
            );
        }

        let mut timer = nwg::AnimationTimer::default();
        let _ = nwg::AnimationTimer::builder()
            .parent(&window)
            .interval(std::time::Duration::from_millis(1000))
            .active(true)
            .build(&mut timer);

        TopBar {
            window,
            timer,
            pal,
            f_ui: theme::make_font(14, false),
            f_bold: theme::make_font(15, true),
            f_small: theme::make_font(12, false),
            cpu: RefCell::new(sys::CpuMeter::new()),
            tasks: RefCell::new(enum_windows()),
            hits: RefCell::new(Vec::new()),
            hover: RefCell::new(None),
            show_stats: cfg.topbar_show_stats,
            tick: RefCell::new(0),
            start_menu: RefCell::new(None),
            start_handler: RefCell::new(None),
        }
    }

    fn refresh_tasks(&self) {
        *self.tasks.borrow_mut() = enum_windows();
    }

    fn toggle_start(&self) {
        {
            let mut sm = self.start_menu.borrow_mut();
            if let Some(menu) = sm.as_ref() {
                menu.window.set_visible(false);
                if let Some(h) = self.start_handler.borrow_mut().take() {
                    nwg::unbind_event_handler(&h);
                }
                *sm = None;
                return;
            }
        }
        let menu = Rc::new(StartMenu::build());
        menu.window.set_visible(true);

        let menu2 = menu.clone();
        let handler = nwg::full_bind_event_handler(&menu.window.handle, move |evt, _data, handle| {
            match evt {
                nwg::Event::OnWindowClose => {
                    menu2.window.set_visible(false);
                }
                nwg::Event::OnButtonClick => {
                    if handle == menu2.btn_close.handle {
                        menu2.window.set_visible(false);
                    } else if handle == menu2.btn_settings.handle {
                        util::spawn_mode("settings", None);
                        menu2.window.set_visible(false);
                    } else if handle == menu2.btn_taskmgr.handle {
                        util::spawn_mode("taskmgr", None);
                        menu2.window.set_visible(false);
                    } else if handle == menu2.btn_explorer.handle {
                        util::spawn_mode("explorer", None);
                        menu2.window.set_visible(false);
                    } else if handle == menu2.btn_search.handle {
                        util::spawn_mode("search", None);
                        menu2.window.set_visible(false);
                    } else if handle == menu2.btn_shutdown.handle {
                        menu2.window.set_visible(false);
                        power_menu();
                    }
                }
                nwg::Event::OnListBoxDoubleClick => {
                    if handle == menu2.apps.handle {
                        menu2.open_selected();
                    }
                }
                nwg::Event::OnTextInput => {
                    if handle == menu2.search_box.handle {
                        menu2.filter(&menu2.search_box.text());
                    }
                }
                _ => {}
            }
        });
        *self.start_handler.borrow_mut() = Some(handler);
        *self.start_menu.borrow_mut() = Some(menu);
    }

    fn paint(&self, hdc: HDC) {
        let w = screen_width();
        let pal = &self.pal;
        theme::fill(hdc, 0, 0, w, BAR_H, pal.bg);
        theme::hline(hdc, 0, w, BAR_H - 1, pal.border);

        let mut hits: Vec<Hit> = Vec::new();
        let hover = *self.hover.borrow();

        let start_rect = RECT { left: 6, top: 5, right: 106, bottom: BAR_H - 6 };
        if hover == Some(0) {
            theme::round_rect(hdc, start_rect.left, start_rect.top, 100, BAR_H - 11, 8, pal.bg3);
        }
        theme::round_rect(hdc, 12, 10, 22, 22, 6, pal.accent);
        theme::text(hdc, "N", 12, 10, 22, 22, theme::rgb(255, 255, 255), &self.f_bold, ALIGN_CENTER | ALIGN_VCENTER);
        theme::text(hdc, "开始", 42, 5, 60, BAR_H - 11, pal.text, &self.f_ui, ALIGN_LEFT | ALIGN_VCENTER);
        hits.push(Hit { r: start_rect, a: Action::Start });

        let mut right = w - 14;
        let menu_rect = RECT { left: right - 34, top: 6, right, bottom: BAR_H - 6 };
        if hover == Some(1000) {
            theme::round_rect(hdc, menu_rect.left, menu_rect.top, 34, BAR_H - 12, 6, pal.bg3);
        }
        theme::text(hdc, "≡", menu_rect.left, menu_rect.top, 34, BAR_H - 12, pal.text, &self.f_bold, ALIGN_CENTER | ALIGN_VCENTER);
        hits.push(Hit { r: menu_rect, a: Action::Settings });
        right -= 44;

        let clock_rect = RECT { left: right - 104, top: 4, right, bottom: BAR_H - 4 };
        let (time_s, date_s) = clock_text();
        theme::text(hdc, &time_s, clock_rect.left, 3, 104, 20, pal.text, &self.f_bold, ALIGN_RIGHT | ALIGN_VCENTER);
        theme::text(hdc, &date_s, clock_rect.left, 20, 104, 16, pal.muted, &self.f_small, ALIGN_RIGHT | ALIGN_VCENTER);
        hits.push(Hit { r: clock_rect, a: Action::Clock });
        right -= 116;

        if self.show_stats {
            let mem = sys::mem_info();
            let cpu = self.cpu.borrow().usage;
            let stat_w = 150;
            let sx = right - stat_w;
            theme::text(hdc, "CPU", sx, 6, 28, 14, pal.muted, &self.f_small, ALIGN_LEFT | ALIGN_VCENTER);
            theme::round_rect(hdc, sx + 30, 10, 60, 6, 3, pal.bg3);
            theme::round_rect(hdc, sx + 30, 10, (60.0 * cpu / 100.0) as i32, 6, 3, if cpu > 80.0 { pal.danger } else { pal.accent });
            theme::text(hdc, &format!("{:.0}%", cpu), sx + 94, 6, 44, 14, pal.text, &self.f_small, ALIGN_LEFT | ALIGN_VCENTER);

            theme::text(hdc, "内存", sx, 22, 28, 14, pal.muted, &self.f_small, ALIGN_LEFT | ALIGN_VCENTER);
            theme::round_rect(hdc, sx + 30, 26, 60, 6, 3, pal.bg3);
            theme::round_rect(hdc, sx + 30, 26, (60.0 * mem.percent / 100.0) as i32, 6, 3, if mem.percent > 85.0 { pal.danger } else { pal.accent2 });
            theme::text(hdc, &format!("{:.0}%", mem.percent), sx + 94, 22, 44, 14, pal.text, &self.f_small, ALIGN_LEFT | ALIGN_VCENTER);
            right -= stat_w + 10;
        }

        let fg = unsafe { GetForegroundWindow() } as isize;
        let tasks = self.tasks.borrow();
        let mut x = 122;
        let max_x = right - 10;
        for (i, t) in tasks.iter().enumerate() {
            if x + 60 > max_x {
                break;
            }
            let label = t.title.clone();
            let tw = theme::text_width(hdc, &label, &self.f_ui);
            let bw = (tw + 30).clamp(90, 220);
            let r = RECT { left: x, top: 5, right: x + bw, bottom: BAR_H - 6 };
            let is_active = t.hwnd == fg;
            if is_active {
                theme::round_rect(hdc, x, 5, bw, BAR_H - 11, 8, pal.bg3);
                theme::round_rect(hdc, x + 8, BAR_H - 9, bw - 16, 3, 1, pal.accent);
            } else if hover == Some(10 + i) {
                theme::round_rect(hdc, x, 5, bw, BAR_H - 11, 8, pal.bg2);
            }
            let shown = truncate(hdc, &label, &self.f_ui, bw - 24);
            theme::text(hdc, &shown, x + 12, 5, bw - 20, BAR_H - 11, if is_active { pal.text } else { pal.muted }, &self.f_ui, ALIGN_LEFT | ALIGN_VCENTER);
            hits.push(Hit { r, a: Action::Task(t.hwnd) });
            x += bw + 4;
        }

        *self.hits.borrow_mut() = hits;
    }

    fn hit_test(&self, x: i32, y: i32) -> Option<Action> {
        for h in self.hits.borrow().iter() {
            if x >= h.r.left && x < h.r.right && y >= h.r.top && y < h.r.bottom {
                return Some(h.a.clone());
            }
        }
        None
    }

    fn hover_index(&self, x: i32, y: i32) -> Option<usize> {
        let hits = self.hits.borrow();
        let mut task_no = 0usize;
        for h in hits.iter() {
            if x >= h.r.left && x < h.r.right && y >= h.r.top && y < h.r.bottom {
                return match h.a {
                    Action::Start => Some(0),
                    Action::Settings => Some(1000),
                    Action::Task(_) => Some(10 + task_no),
                    _ => None,
                };
            }
            if let Action::Task(_) = h.a {
                task_no += 1;
            }
        }
        None
    }

    fn on_click(&self, x: i32, y: i32) {
        if let Some(a) = self.hit_test(x, y) {
            match a {
                Action::Start => self.toggle_start(),
                Action::Settings => {
                    util::spawn_mode("settings", None);
                }
                Action::Clock => {
                    util::spawn_mode("taskmgr", None);
                }
                Action::Task(h) => {
                    let hwnd = h as HWND;
                    unsafe {
                        if IsIconic(hwnd) != 0 {
                            ShowWindow(hwnd, SW_RESTORE);
                        }
                        if GetForegroundWindow() == hwnd {
                            ShowWindow(hwnd, SW_MINIMIZE);
                        } else {
                            SetForegroundWindow(hwnd);
                        }
                    }
                }
            }
        }
    }

    fn on_right_click(&self, x: i32, y: i32) {
        if let Some(Action::Task(h)) = self.hit_test(x, y) {
            unsafe {
                PostMessageW(h as HWND, WM_CLOSE, 0, 0);
            }
        }
    }
}

fn truncate(hdc: HDC, s: &str, font: &theme::Font, max_w: i32) -> String {
    if theme::text_width(hdc, s, font) <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        let mut test = out.clone();
        test.push(c);
        test.push('…');
        if theme::text_width(hdc, &test, font) > max_w {
            break;
        }
        out.push(c);
    }
    format!("{}…", out)
}

fn clock_text() -> (String, String) {
    use winapi::um::minwinbase::SYSTEMTIME;
    use winapi::um::sysinfoapi::GetLocalTime;
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        let week = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
        (
            format!("{:02}:{:02}", st.wHour, st.wMinute),
            format!("{}月{}日 {}", st.wMonth, st.wDay, week[(st.wDayOfWeek as usize).min(6)]),
        )
    }
}

// ---------------------------------------------------------------- AppBar

fn register_appbar(hwnd: HWND, width: i32) {
    use winapi::um::shellapi::{SHAppBarMessage, APPBARDATA, ABE_TOP, ABM_NEW, ABM_SETPOS};
    unsafe {
        let mut data: APPBARDATA = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
        data.hWnd = hwnd;
        SHAppBarMessage(ABM_NEW, &mut data);
        data.uEdge = ABE_TOP;
        data.rc.left = 0;
        data.rc.top = 0;
        data.rc.right = width;
        data.rc.bottom = BAR_H;
        SHAppBarMessage(ABM_SETPOS, &mut data);
    }
}

// ---------------------------------------------------------------- 开始菜单

pub struct StartMenu {
    pub window: nwg::Window,
    pub search_box: nwg::TextInput,
    pub apps: nwg::ListBox<String>,
    pub btn_close: nwg::Button,
    pub btn_settings: nwg::Button,
    pub btn_taskmgr: nwg::Button,
    pub btn_explorer: nwg::Button,
    pub btn_search: nwg::Button,
    pub btn_shutdown: nwg::Button,
    entries: RefCell<Vec<(String, String)>>,
}

fn scan_start_menu() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut roots = Vec::new();
    if let Some(p) = std::env::var_os("ProgramData") {
        roots.push(std::path::PathBuf::from(p).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(p) = std::env::var_os("APPDATA") {
        roots.push(std::path::PathBuf::from(p).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    for root in roots {
        walk_lnk(&root, 0, &mut out);
    }
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

fn walk_lnk(dir: &std::path::Path, depth: u32, out: &mut Vec<(String, String)>) {
    if depth > 4 || out.len() > 600 {
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk_lnk(&p, depth + 1, out);
        } else if p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) {
            if let Some(stem) = p.file_stem() {
                let name = stem.to_string_lossy().to_string();
                let low = name.to_lowercase();
                if low.contains("uninstall") || low.contains("卸载") || low.contains("readme") {
                    continue;
                }
                out.push((name, p.to_string_lossy().to_string()));
            }
        }
    }
}

impl StartMenu {
    pub fn build() -> StartMenu {
        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .size((520, 580))
            .position((6, BAR_H + 2))
            .title("NovaShell 开始菜单")
            .flags(nwg::WindowFlags::POPUP | nwg::WindowFlags::VISIBLE)
            .build(&mut window)
            .unwrap();

        let mut search_box = nwg::TextInput::default();
        nwg::TextInput::builder()
            .text("")
            .parent(&window)
            .position((14, 12))
            .size((462, 30))
            .build(&mut search_box)
            .unwrap();

        let entries = scan_start_menu();
        let names: Vec<String> = entries.iter().map(|e| e.0.clone()).collect();

        let mut apps = nwg::ListBox::default();
        nwg::ListBox::builder()
            .collection(names)
            .parent(&window)
            .position((14, 52))
            .size((462, 420))
            .build(&mut apps)
            .unwrap();

        let mk = |text: &str, x: i32, y: i32, w: i32| -> nwg::Button {
            let mut b = nwg::Button::default();
            nwg::Button::builder()
                .text(text)
                .parent(&window)
                .position((x, y))
                .size((w, 34))
                .build(&mut b)
                .unwrap();
            b
        };
        let btn_explorer = mk("文件管理器", 14, 486, 116);
        let btn_search = mk("搜索", 134, 486, 80);
        let btn_taskmgr = mk("任务管理器", 218, 486, 108);
        let btn_settings = mk("设置", 330, 486, 80);
        let btn_shutdown = mk("电源", 414, 486, 62);
        let btn_close = mk("关闭菜单", 14, 528, 110);

        StartMenu {
            window,
            search_box,
            apps,
            btn_close,
            btn_settings,
            btn_taskmgr,
            btn_explorer,
            btn_search,
            btn_shutdown,
            entries: RefCell::new(entries),
        }
    }

    fn filter(&self, text: &str) {
        let q = text.trim().to_lowercase();
        let list: Vec<String> = self
            .entries
            .borrow()
            .iter()
            .filter(|e| q.is_empty() || e.0.to_lowercase().contains(&q))
            .map(|e| e.0.clone())
            .collect();
        self.apps.set_collection(list);
    }

    fn open_selected(&self) {
        if let Some(i) = self.apps.selection() {
            let q = self.search_box.text().trim().to_lowercase();
            let filtered: Vec<(String, String)> = self
                .entries
                .borrow()
                .iter()
                .filter(|e| q.is_empty() || e.0.to_lowercase().contains(&q))
                .cloned()
                .collect();
            if let Some((_, path)) = filtered.get(i) {
                util::open_path(std::path::Path::new(path));
            }
        }
    }
}

// ---------------------------------------------------------------- 入口

pub fn run(_arg: Option<&str>) {
    if nwg::init().is_err() {
        return;
    }
    let bar = Rc::new(TopBar::build());
    let cfg = Config::load();
    if cfg.hide_system_taskbar {
        sys::set_system_taskbar_visible(false);
    }

    let win_handle = bar.window.handle.clone();
    let hwnd = win_handle.hwnd().unwrap_or(std::ptr::null_mut()) as HWND;
    register_appbar(hwnd, screen_width());

    let handler = {
        let bar = bar.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, evt_data, handle| match evt {
            nwg::Event::OnWindowClose => {
                sys::set_system_taskbar_visible(true);
                nwg::stop_thread_dispatch();
            }
            nwg::Event::OnPaint => {
                if let nwg::EventData::OnPaint(p) = evt_data {
                    let ps = p.begin_paint();
                    bar.paint(ps.hdc);
                    p.end_paint(&ps);
                }
            }
            nwg::Event::OnTimerTick => {
                if handle == bar.timer.handle {
                    bar.cpu.borrow_mut().sample();
                    {
                        let mut t = bar.tick.borrow_mut();
                        *t += 1;
                        if *t % 2 == 0 {
                            bar.refresh_tasks();
                        }
                        if *t % 5 == 0 {
                            register_appbar(hwnd, screen_width());
                        }
                    }
                    if let Some(h) = bar.window.handle.hwnd() {
                        unsafe {
                            InvalidateRect(h as HWND, std::ptr::null(), 0);
                        }
                    }
                }
            }
            nwg::Event::OnMouseMove => {
                let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut pt);
                    let mut r: RECT = std::mem::zeroed();
                    if let Some(h) = bar.window.handle.hwnd() {
                        GetWindowRect(h as HWND, &mut r);
                    }
                    let x = pt.x - r.left;
                    let y = pt.y - r.top;
                    let new = bar.hover_index(x, y);
                    let changed = *bar.hover.borrow() != new;
                    *bar.hover.borrow_mut() = new;
                    if changed {
                        if let Some(h) = bar.window.handle.hwnd() {
                            InvalidateRect(h as HWND, std::ptr::null(), 0);
                        }
                    }
                }
            }
            nwg::Event::OnMousePress(nwg::MousePressEvent::MousePressLeftUp) => {
                let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut pt);
                    let mut r: RECT = std::mem::zeroed();
                    if let Some(h) = bar.window.handle.hwnd() {
                        GetWindowRect(h as HWND, &mut r);
                    }
                    bar.on_click(pt.x - r.left, pt.y - r.top);
                }
            }
            nwg::Event::OnMousePress(nwg::MousePressEvent::MousePressRightUp) => {
                let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut pt);
                    let mut r: RECT = std::mem::zeroed();
                    if let Some(h) = bar.window.handle.hwnd() {
                        GetWindowRect(h as HWND, &mut r);
                    }
                    bar.on_right_click(pt.x - r.left, pt.y - r.top);
                }
            }
            _ => {}
        })
    };

    let erase = nwg::bind_raw_event_handler(&win_handle, 0x4E57_0002, |_h, msg, _w, _l| {
        if msg == 0x0014 {
            Some(1)
        } else {
            None
        }
    })
    .ok();

    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    if let Some(e) = erase {
        nwg::unbind_raw_event_handler(&e);
    }
    sys::set_system_taskbar_visible(true);
}
fn power_menu() {
    use winapi::um::winuser::*;
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return;
        }
        AppendMenuW(hmenu, MF_STRING, 1, util::wide("锁定").as_ptr());
        AppendMenuW(hmenu, MF_STRING, 2, util::wide("注销").as_ptr());
        AppendMenuW(hmenu, MF_STRING, 3, util::wide("睡眠").as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(hmenu, MF_STRING, 4, util::wide("重启").as_ptr());
        AppendMenuW(hmenu, MF_STRING, 5, util::wide("关机").as_ptr());

        let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(GetForegroundWindow());
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            GetForegroundWindow(),
            std::ptr::null(),
        );
        DestroyMenu(hmenu);
        match cmd {
            1 => {
                let _ = std::process::Command::new("rundll32.exe")
                    .args(["user32.dll,LockWorkStation"])
                    .spawn();
            }
            2 => {
                if util::confirm("注销", "确定要注销当前用户吗？请先保存工作。") {
                    let _ = std::process::Command::new("shutdown").args(["/l"]).spawn();
                }
            }
            3 => {
                let _ = std::process::Command::new("rundll32.exe")
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                    .spawn();
            }
            4 => {
                if util::confirm("重启", "确定要立即重启电脑吗？请先保存工作。") {
                    let _ = std::process::Command::new("shutdown").args(["/r", "/t", "0"]).spawn();
                }
            }
            5 => {
                if util::confirm("关机", "确定要立即关机吗？请先保存工作。") {
                    let _ = std::process::Command::new("shutdown").args(["/s", "/t", "0"]).spawn();
                }
            }
            _ => {}
        }
    }
}
