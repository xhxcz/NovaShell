//! 标签式文件管理器。
#![allow(dead_code)]

use crate::sys;
use crate::theme;
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use winapi::shared::windef::HWND;

#[derive(Clone)]
struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
    modified: String,
    kind: String,
}

struct TabState {
    path: PathBuf,
    history: Vec<PathBuf>,
    index: usize,
}

#[derive(Clone)]
struct Place {
    name: String,
    path: PathBuf,
}

#[derive(Clone)]
enum EditMode {
    NewFolder,
    Rename(PathBuf),
}

pub struct Explorer {
    window: nwg::Window,
    txt_path: nwg::TextInput,
    lv: nwg::ListView,
    places: nwg::ListBox<String>,
    lbl_status: nwg::Label,
    btn_back: nwg::Button,
    btn_fwd: nwg::Button,
    btn_up: nwg::Button,
    btn_refresh: nwg::Button,
    btn_new: nwg::Button,
    btn_delete: nwg::Button,
    btn_rename: nwg::Button,
    tab_buttons: Vec<nwg::Button>,
    btn_plus: nwg::Button,
    lbl_edit: nwg::Label,
    txt_edit: nwg::TextInput,
    btn_ok: nwg::Button,
    btn_cancel: nwg::Button,

    tabs: RefCell<Vec<TabState>>,
    active: RefCell<usize>,
    entries: RefCell<Vec<Entry>>,
    place_list: Vec<Place>,
    sort: RefCell<(usize, bool)>,
    edit_mode: RefCell<Option<EditMode>>,
    pal: theme::Palette,
}

fn kind_of(path: &Path, is_dir: bool) -> String {
    if is_dir {
        return "文件夹".to_string();
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "exe" => "应用程序",
        "lnk" => "快捷方式",
        "txt" | "md" | "log" => "文本文档",
        "doc" | "docx" => "Word 文档",
        "xls" | "xlsx" | "csv" => "Excel 表格",
        "ppt" | "pptx" => "演示文稿",
        "pdf" => "PDF 文档",
        "png" => "PNG 图片",
        "jpg" | "jpeg" => "JPEG 图片",
        "gif" => "GIF 图片",
        "bmp" => "BMP 图片",
        "webp" => "WebP 图片",
        "mp4" | "mkv" | "avi" => "视频文件",
        "mp3" | "wav" | "flac" => "音频文件",
        "zip" | "7z" | "rar" => "压缩文件",
        "rs" => "Rust 源文件",
        "json" | "ini" | "toml" | "xml" => "配置文件",
        "" => "文件",
        other => other,
    }
    .to_string()
}

fn read_dir_entries(path: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(path) {
        for e in rd.flatten() {
            let p = e.path();
            let meta = match e.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let is_dir = meta.is_dir();
            let name = e.file_name().to_string_lossy().to_string();
            if name == "." || name == ".." {
                continue;
            }
            out.push(Entry {
                kind: kind_of(&p, is_dir),
                name,
                path: p,
                is_dir,
                size: if is_dir { 0 } else { meta.len() },
                modified: util::file_time_str(&meta),
            });
        }
    }
    out
}

impl Explorer {
    pub fn build(start: Option<&str>) -> Explorer {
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
            .size((1180, 740))
            .position((160, 90))
            .title("NovaShell 文件管理器")
            .flags(nwg::WindowFlags::MAIN_WINDOW | nwg::WindowFlags::RESIZABLE)
            .build(&mut window)
            .unwrap();

        let mk_btn = |text: &str, x: i32, y: i32, w: i32| -> nwg::Button {
            let mut b = nwg::Button::default();
            nwg::Button::builder()
                .text(text)
                .parent(&window)
                .position((x, y))
                .size((w, 30))
                .build(&mut b)
                .unwrap();
            b
        };

        let btn_back = mk_btn("←", 12, 10, 38);
        let btn_fwd = mk_btn("→", 54, 10, 38);
        let btn_up = mk_btn("↑", 96, 10, 38);
        let btn_refresh = mk_btn("⟳", 138, 10, 38);
        let mut txt_path = nwg::TextInput::default();
        nwg::TextInput::builder()
            .text("")
            .parent(&window)
            .position((184, 11))
            .size((600, 28))
            .build(&mut txt_path)
            .unwrap();
        let btn_new = mk_btn("新建文件夹", 796, 10, 110);
        let btn_delete = mk_btn("删除", 912, 10, 70);
        let btn_rename = mk_btn("重命名", 988, 10, 80);

        let mut tab_buttons = Vec::new();
        for i in 0..5 {
            let mut b = nwg::Button::default();
            nwg::Button::builder()
                .text("")
                .parent(&window)
                .position((12 + i * 152, 48))
                .size((146, 26))
                .build(&mut b)
                .unwrap();
            b.set_visible(false);
            tab_buttons.push(b);
        }
        let btn_plus = mk_btn("+ 新标签", 12 + 5 * 152, 48, 100);

        let mut place_list: Vec<Place> = Vec::new();
        place_list.push(Place { name: "此电脑".into(), path: PathBuf::from("::computer") });
        for d in sys::drives() {
            place_list.push(Place {
                name: format!("{}: {} ({} 可用)", d.letter, d.label, util::fmt_size(d.free)),
                path: PathBuf::from(format!("{}:\\", d.letter)),
            });
        }
        for (name, path) in [
            ("桌面", util::desktop_dir()),
            ("下载", util::downloads_dir()),
            ("用户目录", util::local_appdata()),
            ("临时文件", util::temp_dir()),
        ] {
            place_list.push(Place { name: name.to_string(), path });
        }
        let names: Vec<String> = place_list.iter().map(|p| p.name.clone()).collect();
        let mut places = nwg::ListBox::default();
        nwg::ListBox::builder()
            .collection(names)
            .parent(&window)
            .position((12, 82))
            .size((190, 560))
            .build(&mut places)
            .unwrap();

        let mut lv = nwg::ListView::default();
        nwg::ListView::builder()
            .parent(&window)
            .position((210, 82))
            .size((950, 560))
            .list_style(nwg::ListViewStyle::Detailed)
            .ex_flags(nwg::ListViewExFlags::FULL_ROW_SELECT)
            .build(&mut lv)
            .unwrap();
        let cols: [(i32, nwg::ListViewColumnFlags, &str); 4] = [
            (460, nwg::ListViewColumnFlags::LEFT, "名称"),
            (110, nwg::ListViewColumnFlags::RIGHT, "大小"),
            (150, nwg::ListViewColumnFlags::LEFT, "类型"),
            (170, nwg::ListViewColumnFlags::LEFT, "修改时间"),
        ];
        for (i, (w, fmt, t)) in cols.iter().enumerate() {
            lv.insert_column(nwg::InsertListViewColumn {
                index: Some(i as i32),
                fmt: Some(*fmt),
                width: Some(*w),
                text: Some(t.to_string()),
            });
        }

        let mut lbl_status = nwg::Label::default();
        nwg::Label::builder()
            .text("")
            .parent(&window)
            .position((12, 650))
            .size((1140, 22))
            .build(&mut lbl_status)
            .unwrap();

        let mut lbl_edit = nwg::Label::default();
        nwg::Label::builder()
            .text("名称：")
            .parent(&window)
            .position((12, 684))
            .size((60, 24))
            .build(&mut lbl_edit)
            .unwrap();
        let mut txt_edit = nwg::TextInput::default();
        nwg::TextInput::builder()
            .text("")
            .parent(&window)
            .position((76, 682))
            .size((520, 28))
            .build(&mut txt_edit)
            .unwrap();
        let mut btn_ok = mk_btn("确定", 606, 682, 70);
        let mut btn_cancel = mk_btn("取消", 682, 682, 70);
        lbl_edit.set_visible(false);
        txt_edit.set_visible(false);
        btn_ok.set_visible(false);
        btn_cancel.set_visible(false);

        let start_path = start
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .unwrap_or_else(|| util::known_folder(0x0024).unwrap_or_else(|| PathBuf::from("C:\\")));

        let explorer = Explorer {
            window,
            txt_path,
            lv,
            places,
            lbl_status,
            btn_back,
            btn_fwd,
            btn_up,
            btn_refresh,
            btn_new,
            btn_delete,
            btn_rename,
            tab_buttons,
            btn_plus,
            lbl_edit,
            txt_edit,
            btn_ok,
            btn_cancel,
            tabs: RefCell::new(vec![TabState {
                path: start_path.clone(),
                history: vec![start_path],
                index: 0,
            }]),
            active: RefCell::new(0),
            entries: RefCell::new(Vec::new()),
            place_list,
            sort: RefCell::new((0, true)),
            edit_mode: RefCell::new(None),
            pal,
        };
        explorer.sync_tabs();
        explorer.refresh();
        explorer
    }

    fn current_path(&self) -> PathBuf {
        let a = *self.active.borrow();
        self.tabs.borrow()[a].path.clone()
    }

    fn sync_tabs(&self) {
        let tabs = self.tabs.borrow();
        let active = *self.active.borrow();
        for (i, b) in self.tab_buttons.iter().enumerate() {
            if i < tabs.len() {
                let name = tabs[i]
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| tabs[i].path.display().to_string());
                b.set_text(&format!("{} {}", if i == active { "▸" } else { " " }, name));
                b.set_visible(true);
            } else {
                b.set_visible(false);
            }
        }
    }

    fn navigate(&self, path: PathBuf, push_history: bool) {
        let a = *self.active.borrow();
        {
            let mut tabs = self.tabs.borrow_mut();
            let t = &mut tabs[a];
            t.path = path.clone();
            if push_history {
                t.history.truncate(t.index + 1);
                t.history.push(path);
                t.index = t.history.len() - 1;
            }
        }
        self.sync_tabs();
        self.refresh();
    }

    fn go_history(&self, delta: i32) {
        let a = *self.active.borrow();
        let target = {
            let mut tabs = self.tabs.borrow_mut();
            let t = &mut tabs[a];
            let ni = t.index as i32 + delta;
            if ni < 0 || ni as usize >= t.history.len() {
                None
            } else {
                t.index = ni as usize;
                Some(t.history[ni as usize].clone())
            }
        };
        if let Some(p) = target {
            self.navigate(p, false);
        }
    }

    fn refresh(&self) {
        let path = self.current_path();
        self.txt_path.set_text(&path.display().to_string());

        let mut list = if path.as_os_str() == "::computer" {
            let mut v = Vec::new();
            for d in sys::drives() {
                v.push(Entry {
                    name: format!("{}: {}", d.letter, d.label),
                    path: PathBuf::from(format!("{}:\\", d.letter)),
                    is_dir: true,
                    size: 0,
                    modified: String::new(),
                    kind: format!("磁盘  {} 可用 / {}", util::fmt_size(d.free), util::fmt_size(d.total)),
                });
            }
            v
        } else {
            read_dir_entries(&path)
        };

        let (col, asc) = *self.sort.borrow();
        list.sort_by(|a, b| {
            if a.is_dir != b.is_dir {
                return if a.is_dir { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
            }
            let ord = match col {
                1 => a.size.cmp(&b.size),
                2 => a.kind.cmp(&b.kind),
                3 => a.modified.cmp(&b.modified),
                _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            if asc { ord } else { ord.reverse() }
        });

        self.lv.clear();
        let mut total = 0u64;
        let mut dirs = 0;
        for e in &list {
            let size = if e.is_dir { "<文件夹>".to_string() } else { util::fmt_size(e.size) };
            let modi = if e.modified.is_empty() { "-".to_string() } else { e.modified.clone() };
            self.lv.insert_items_row(None, &[e.name.clone(), size, e.kind.clone(), modi]);
            total += e.size;
            if e.is_dir {
                dirs += 1;
            }
        }
        self.lbl_status.set_text(&format!(
            "{} 个项目（{} 个文件夹）  ·  文件合计 {}  ·  {}",
            list.len(),
            dirs,
            util::fmt_size(total),
            path.display()
        ));
        *self.entries.borrow_mut() = list;
    }

    fn selected_entry(&self) -> Option<Entry> {
        self.lv
            .selected_item()
            .and_then(|i| self.entries.borrow().get(i).cloned())
    }

    fn open_selected(&self) {
        if let Some(e) = self.selected_entry() {
            if e.is_dir {
                self.navigate(e.path, true);
            } else {
                util::open_path(&e.path);
            }
        }
    }

    fn go_up(&self) {
        let p = self.current_path();
        if p.as_os_str() == "::computer" {
            return;
        }
        if let Some(parent) = p.parent() {
            let target = if parent.as_os_str().is_empty() {
                PathBuf::from("::computer")
            } else {
                parent.to_path_buf()
            };
            self.navigate(target, true);
        } else {
            self.navigate(PathBuf::from("::computer"), true);
        }
    }

    fn show_edit(&self, mode: EditMode, default: &str) {
        self.lbl_edit.set_visible(true);
        self.txt_edit.set_visible(true);
        self.btn_ok.set_visible(true);
        self.btn_cancel.set_visible(true);
        self.txt_edit.set_text(default);
        self.txt_edit.set_focus();
        *self.edit_mode.borrow_mut() = Some(mode);
    }

    fn hide_edit(&self) {
        self.lbl_edit.set_visible(false);
        self.txt_edit.set_visible(false);
        self.btn_ok.set_visible(false);
        self.btn_cancel.set_visible(false);
        *self.edit_mode.borrow_mut() = None;
    }

    fn commit_edit(&self) {
        let mode = self.edit_mode.borrow().clone();
        let text = self.txt_edit.text();
        let name = text.trim().to_string();
        if name.is_empty() {
            self.hide_edit();
            return;
        }
        match mode {
            Some(EditMode::NewFolder) => {
                let target = self.current_path().join(&name);
                if std::fs::create_dir_all(&target).is_err() {
                    util::error_box("新建失败", "无法创建文件夹，可能没有权限或名称非法。");
                }
            }
            Some(EditMode::Rename(src)) => {
                let dst = src.with_file_name(&name);
                if std::fs::rename(&src, &dst).is_err() {
                    util::error_box("重命名失败", "目标名称可能已存在，或文件正在被占用。");
                }
            }
            None => {}
        }
        self.hide_edit();
        self.refresh();
    }

    fn delete_selected(&self) {
        if let Some(e) = self.selected_entry() {
            if util::confirm("删除", &format!("把“{}”移到回收站？", e.name)) {
                if !sys::delete_to_recycle_bin(&e.path) {
                    util::error_box("删除失败", "文件可能正在使用中，或没有权限。");
                }
                self.refresh();
            }
        }
    }

    fn context_menu(&self, x: i32, y: i32) {
        use winapi::um::winuser::*;
        unsafe {
            let hmenu = CreatePopupMenu();
            if hmenu.is_null() {
                return;
            }
            AppendMenuW(hmenu, MF_STRING, 1, util::wide("打开").as_ptr());
            AppendMenuW(hmenu, MF_STRING, 2, util::wide("在新标签打开").as_ptr());
            AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(hmenu, MF_STRING, 3, util::wide("重命名").as_ptr());
            AppendMenuW(hmenu, MF_STRING, 4, util::wide("删除到回收站").as_ptr());
            AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(hmenu, MF_STRING, 5, util::wide("复制完整路径").as_ptr());
            AppendMenuW(hmenu, MF_STRING, 6, util::wide("刷新").as_ptr());

            let hwnd = self.window.handle.hwnd().unwrap_or(std::ptr::null_mut()) as HWND;
            let cmd = TrackPopupMenu(
                hmenu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                x,
                y,
                0,
                hwnd,
                std::ptr::null(),
            );
            DestroyMenu(hmenu);
            match cmd {
                1 => self.open_selected(),
                2 => {
                    if let Some(e) = self.selected_entry() {
                        if e.is_dir && self.tabs.borrow().len() < 5 {
                            let n = {
                                let mut tabs = self.tabs.borrow_mut();
                                tabs.push(TabState {
                                    path: e.path.clone(),
                                    history: vec![e.path.clone()],
                                    index: 0,
                                });
                                tabs.len()
                            };
                            *self.active.borrow_mut() = n - 1;
                            self.sync_tabs();
                            self.refresh();
                        }
                    }
                }
                3 => {
                    if let Some(e) = self.selected_entry() {
                        self.show_edit(EditMode::Rename(e.path.clone()), &e.name);
                    }
                }
                4 => self.delete_selected(),
                5 => {
                    if let Some(e) = self.selected_entry() {
                        copy_to_clipboard(&e.path.to_string_lossy());
                        self.lbl_status.set_text("完整路径已复制到剪贴板");
                    }
                }
                6 => self.refresh(),
                _ => {}
            }
        }
    }
}

fn copy_to_clipboard(text: &str) {
    use winapi::um::winbase::{GlobalAlloc, GlobalLock, GlobalUnlock};
    use winapi::um::winuser::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData, CF_UNICODETEXT};
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return;
        }
        EmptyClipboard();
        let w = util::wide(text);
        let bytes = w.len() * 2;
        let h = GlobalAlloc(0x0042, bytes);
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u8;
            std::ptr::copy_nonoverlapping(w.as_ptr() as *const u8, p, bytes);
            GlobalUnlock(h);
            SetClipboardData(CF_UNICODETEXT, h);
        }
        CloseClipboard();
    }
}

pub fn run(start: Option<&str>) {
    if nwg::init().is_err() {
        return;
    }
    let app = Rc::new(Explorer::build(start));

    let win_handle = app.window.handle.clone();
    let handler = {
        let app = app.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, evt_data, handle| match evt {
            nwg::Event::OnWindowClose => nwg::stop_thread_dispatch(),
            nwg::Event::OnButtonClick => {
                if handle == app.btn_back.handle {
                    app.go_history(-1);
                } else if handle == app.btn_fwd.handle {
                    app.go_history(1);
                } else if handle == app.btn_up.handle {
                    app.go_up();
                } else if handle == app.btn_refresh.handle {
                    app.refresh();
                } else if handle == app.btn_new.handle {
                    app.show_edit(EditMode::NewFolder, "新建文件夹");
                } else if handle == app.btn_delete.handle {
                    app.delete_selected();
                } else if handle == app.btn_rename.handle {
                    if let Some(e) = app.selected_entry() {
                        app.show_edit(EditMode::Rename(e.path.clone()), &e.name);
                    }
                } else if handle == app.btn_ok.handle {
                    app.commit_edit();
                } else if handle == app.btn_cancel.handle {
                    app.hide_edit();
                } else if handle == app.btn_plus.handle {
                    if app.tabs.borrow().len() < 5 {
                        let p = app.current_path();
                        let n = {
                            let mut tabs = app.tabs.borrow_mut();
                            tabs.push(TabState { path: p.clone(), history: vec![p], index: 0 });
                            tabs.len()
                        };
                        *app.active.borrow_mut() = n - 1;
                        app.sync_tabs();
                        app.refresh();
                    }
                } else {
                    for (i, b) in app.tab_buttons.iter().enumerate() {
                        if handle == b.handle {
                            *app.active.borrow_mut() = i;
                            app.sync_tabs();
                            app.refresh();
                            return;
                        }
                    }
                }
            }
            nwg::Event::OnListViewDoubleClick => {
                if handle == app.lv.handle {
                    app.open_selected();
                }
            }
            nwg::Event::OnListViewRightClick => {
                if handle == app.lv.handle {
                    let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
                    unsafe {
                        winapi::um::winuser::GetCursorPos(&mut pt);
                    }
                    app.context_menu(pt.x, pt.y);
                }
            }
            nwg::Event::OnListViewColumnClick => {
                if handle == app.lv.handle {
                    if let nwg::EventData::OnListViewItemIndex { column_index, .. } = evt_data {
                        {
                            let mut s = app.sort.borrow_mut();
                            if s.0 == column_index {
                                s.1 = !s.1;
                            } else {
                                *s = (column_index, true);
                            }
                        }
                        app.refresh();
                    }
                }
            }
            nwg::Event::OnListBoxSelect => {
                if handle == app.places.handle {
                    if let Some(i) = app.places.selection() {
                        if let Some(p) = app.place_list.get(i).cloned() {
                            app.navigate(p.path, true);
                        }
                    }
                }
            }
            nwg::Event::OnKeyPress => {
                if let nwg::EventData::OnKey(k) = evt_data {
                    if handle == app.txt_edit.handle {
                        if k == nwg::keys::RETURN {
                            app.commit_edit();
                        } else if k == nwg::keys::ESCAPE {
                            app.hide_edit();
                        }
                    } else if handle == app.txt_path.handle && k == nwg::keys::RETURN {
                        let p = PathBuf::from(app.txt_path.text());
                        if p.exists() {
                            app.navigate(p, true);
                        }
                    }
                }
            }
            nwg::Event::OnResize => {
                if let Some(h) = app.window.handle.hwnd() {
                    let mut rc: winapi::shared::windef::RECT = unsafe { std::mem::zeroed() };
                    unsafe {
                        winapi::um::winuser::GetClientRect(h as HWND, &mut rc);
                    }
                    let w = rc.right - rc.left;
                    let hh = rc.bottom - rc.top;
                    app.lv.set_size((w - 214) as u32, (hh - 200) as u32);
                    app.places.set_size(190, (hh - 200) as u32);
                    app.lbl_status.set_position(12, hh - 92);
                    app.lbl_edit.set_position(12, hh - 58);
                    app.txt_edit.set_position(76, hh - 60);
                    app.btn_ok.set_position(606, hh - 60);
                    app.btn_cancel.set_position(682, hh - 60);
                    app.txt_path.set_size((w - 800) as u32, 28);
                    app.btn_new.set_position(w - 344, 10);
                    app.btn_delete.set_position(w - 228, 10);
                    app.btn_rename.set_position(w - 152, 10);
                }
            }
            _ => {}
        })
    };

    app.window.set_visible(true);
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
}