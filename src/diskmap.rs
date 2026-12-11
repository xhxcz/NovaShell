//! 磁盘空间地图：矩形树图（treemap），点击下钻。
#![allow(dead_code)]

use crate::sys;
use crate::theme::{self, ALIGN_LEFT, ALIGN_VCENTER};
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use winapi::shared::windef::{HDC, HWND, RECT};
use winapi::um::winuser::GetClientRect;

struct Node {
    name: String,
    path: PathBuf,
    size: u64,
    is_dir: bool,
    children: Vec<usize>,
}

struct ScanResult {
    nodes: Vec<Node>,
    root: usize,
    total: u64,
    elapsed_ms: u128,
}

pub struct DiskMap {
    window: nwg::Window,
    txt_path: nwg::TextInput,
    combo_drive: nwg::ComboBox<String>,
    btn_scan: nwg::Button,
    btn_back: nwg::Button,
    btn_open: nwg::Button,
    canvas: nwg::ExternCanvas,
    lv: nwg::ListView,
    lbl_status: nwg::Label,
    pal: theme::Palette,
    f_small: theme::Font,
    f_bold: theme::Font,
    nodes: RefCell<Vec<Node>>,
    current: RefCell<usize>,
    stack: RefCell<Vec<usize>>,
    rects: RefCell<Vec<(usize, RECT)>>,
    hover: RefCell<Option<usize>>,
    scanning: RefCell<bool>,
}

const MAX_DEPTH: u32 = 6;

fn scan_dir(path: &Path, depth: u32, nodes: &mut Vec<Node>, budget: &mut u64) -> usize {
    let mut size = 0u64;
    let mut children = Vec::new();
    let mut files: Vec<(String, PathBuf, u64)> = Vec::new();
    let mut dirs: Vec<(String, PathBuf)> = Vec::new();

    if let Ok(rd) = std::fs::read_dir(path) {
        for e in rd.flatten() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => {
                    let name = e.file_name().to_string_lossy().to_string();
                    dirs.push((name, p));
                }
                Ok(t) if t.is_file() => {
                    let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                    size += len;
                    files.push((e.file_name().to_string_lossy().to_string(), p, len));
                }
                _ => {}
            }
        }
    }

    let mut child_dirs: Vec<(String, PathBuf, u64)> = Vec::new();
    for (name, p) in dirs {
        let before = nodes.len();
        let idx = if depth < MAX_DEPTH && *budget > 0 {
            scan_dir(&p, depth + 1, nodes, budget)
        } else {
            nodes.push(Node {
                name: name.clone(),
                path: p.clone(),
                size: 0,
                is_dir: true,
                children: Vec::new(),
            });
            let idx = nodes.len() - 1;
            let s = shallow_size(&p);
            nodes[idx].size = s;
            let _ = before;
            idx
        };
        let child_size = nodes[idx].size;
        size += child_size;
        child_dirs.push((name, nodes[idx].path.clone(), idx as u64));
    }

    // 文件按大小取前 40 个，其余聚合
    files.sort_by(|a, b| b.2.cmp(&a.2));
    let mut file_nodes: Vec<(String, PathBuf, u64)> = Vec::new();
    let mut other = 0u64;
    let mut other_count = 0usize;
    for (i, (name, p, len)) in files.into_iter().enumerate() {
        if i < 40 {
            file_nodes.push((name, p, len));
        } else {
            other += len;
            other_count += 1;
        }
    }

    for (_n, _p, idx) in &child_dirs {
        children.push(*idx as usize);
    }
    for (name, p, len) in file_nodes {
        nodes.push(Node { name, path: p, size: len, is_dir: false, children: Vec::new() });
        children.push(nodes.len() - 1);
    }
    if other_count > 0 {
        nodes.push(Node {
            name: format!("其他 {} 个文件", other_count),
            path: path.join("__other__"),
            size: other,
            is_dir: false,
            children: Vec::new(),
        });
        children.push(nodes.len() - 1);
    }

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    nodes.push(Node { name, path: path.to_path_buf(), size, is_dir: true, children });
    nodes.len() - 1
}

fn shallow_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let mut count = 0usize;
    if let Ok(rd) = std::fs::read_dir(path) {
        for e in rd.flatten() {
            if count > 2000 {
                break;
            }
            count += 1;
            if let Ok(m) = e.metadata() {
                if m.is_file() {
                    total += m.len();
                }
            }
        }
    }
    total
}

// ---------------------------------------------------------------- 矩形树图

fn split_nodes(children: &[(usize, u64)], rect: (f32, f32, f32, f32), out: &mut Vec<(usize, (f32, f32, f32, f32))>) {
    if children.is_empty() {
        return;
    }
    if children.len() == 1 {
        out.push((children[0].0, rect));
        return;
    }
    let total: u64 = children.iter().map(|c| c.1).sum();
    if total == 0 {
        return;
    }
    let mut acc = 0u64;
    let mut split = 1;
    for (i, c) in children.iter().enumerate() {
        acc += c.1;
        if acc * 2 >= total {
            split = i + 1;
            break;
        }
    }
    let left = &children[..split];
    let right = &children[split..];
    let left_sum: u64 = left.iter().map(|c| c.1).sum();
    let ratio = left_sum as f32 / total as f32;

    let (x, y, w, h) = rect;
    let vertical = w >= h;
    if vertical {
        let wl = w * ratio;
        split_nodes(left, (x, y, wl, h), out);
        split_nodes(right, (x + wl, y, w - wl, h), out);
    } else {
        let ht = h * ratio;
        split_nodes(left, (x, y, w, ht), out);
        split_nodes(right, (x, y + ht, w, h - ht), out);
    }
}

fn color_for(name: &str, is_dir: bool, pal: &theme::Palette, _size: u64) -> theme::Rgb {
    if is_dir {
        return pal.bg3;
    }
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let base = match ext.as_str() {
        "mp4" | "mkv" | "avi" | "mov" => (248, 113, 113),
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" => (251, 191, 36),
        "zip" | "7z" | "rar" | "iso" => (167, 139, 250),
        "exe" | "dll" | "sys" => (96, 165, 250),
        "doc" | "docx" | "pdf" | "txt" | "md" => (52, 211, 153),
        "mp3" | "wav" | "flac" => (244, 114, 182),
        _ => (148, 163, 184),
    };
    let c = theme::rgb(base.0, base.1, base.2);
    c.mix(pal.bg, 0.35)
}

impl DiskMap {
    pub fn build(start: Option<&str>) -> DiskMap {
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
            .size((1120, 760))
            .position((200, 100))
            .title("NovaShell 磁盘空间地图")
            .flags(nwg::WindowFlags::MAIN_WINDOW | nwg::WindowFlags::RESIZABLE)
            .build(&mut window)
            .unwrap();

        let mut txt_path = nwg::TextInput::default();
        nwg::TextInput::builder()
            .text(start.unwrap_or("C:\\"))
            .parent(&window)
            .position((14, 14))
            .size((560, 30))
            .build(&mut txt_path)
            .unwrap();
        let mut combo_drive = nwg::ComboBox::default();
        let drives: Vec<String> = sys::drives()
            .into_iter()
            .map(|d| format!("{} ({})", d.letter, util::fmt_size(d.total)))
            .collect();
        nwg::ComboBox::builder()
            .parent(&window)
            .position((584, 14))
            .size((120, 240))
            .collection(drives)
            .selected_index(Some(0))
            .build(&mut combo_drive)
            .unwrap();
        let mut btn_scan = nwg::Button::default();
        nwg::Button::builder()
            .text("扫描")
            .parent(&window)
            .position((712, 14))
            .size((80, 30))
            .build(&mut btn_scan)
            .unwrap();
        let mut btn_back = nwg::Button::default();
        nwg::Button::builder()
            .text("返回上级")
            .parent(&window)
            .position((800, 14))
            .size((100, 30))
            .build(&mut btn_back)
            .unwrap();
        let mut btn_open = nwg::Button::default();
        nwg::Button::builder()
            .text("打开选中")
            .parent(&window)
            .position((908, 14))
            .size((100, 30))
            .build(&mut btn_open)
            .unwrap();

        let mut canvas = nwg::ExternCanvas::default();
        nwg::ExternCanvas::builder()
            .parent(Some(&window))
            .position((14, 56))
            .size((760, 620))
            .build(&mut canvas)
            .unwrap();

        let mut lv = nwg::ListView::default();
        nwg::ListView::builder()
            .parent(&window)
            .position((790, 56))
            .size((310, 620))
            .list_style(nwg::ListViewStyle::Detailed)
            .ex_flags(nwg::ListViewExFlags::FULL_ROW_SELECT)
            .build(&mut lv)
            .unwrap();
        let cols: [(i32, nwg::ListViewColumnFlags, &str); 2] = [
            (200, nwg::ListViewColumnFlags::LEFT, "名称"),
            (90, nwg::ListViewColumnFlags::RIGHT, "大小"),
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
            .text("选择磁盘或文件夹，点击“扫描”生成空间地图。")
            .parent(&window)
            .position((14, 686))
            .size((1080, 26))
            .build(&mut lbl_status)
            .unwrap();

        DiskMap {
            window,
            txt_path,
            combo_drive,
            btn_scan,
            btn_back,
            btn_open,
            canvas,
            lv,
            lbl_status,
            pal,
            f_small: theme::make_font(12, false),
            f_bold: theme::make_font(14, true),
            nodes: RefCell::new(Vec::new()),
            current: RefCell::new(0),
            stack: RefCell::new(Vec::new()),
            rects: RefCell::new(Vec::new()),
            hover: RefCell::new(None),
            scanning: RefCell::new(false),
        }
    }

    fn do_scan(&self) {
        if *self.scanning.borrow() {
            return;
        }
        let path = PathBuf::from(self.txt_path.text());
        if !path.exists() {
            util::error_box("扫描失败", "路径不存在。");
            return;
        }
        *self.scanning.borrow_mut() = true;
        self.lbl_status.set_text("正在扫描，请稍候…");
        self.lv.clear();

        let mut nodes: Vec<Node> = Vec::new();
        let mut budget = 260_000u64;
        let started = std::time::Instant::now();
        let root = scan_dir(&path, 0, &mut nodes, &mut budget);
        let total = nodes.get(root).map(|n| n.size).unwrap_or(0);

        *self.nodes.borrow_mut() = nodes;
        *self.current.borrow_mut() = root;
        self.stack.borrow_mut().clear();
        *self.scanning.borrow_mut() = false;

        self.lbl_status.set_text(&format!(
            "扫描完成：{}  ·  {} 个节点  ·  用时 {}",
            util::fmt_size(total),
            util::fmt_count((260_000 - budget) as usize),
            util::fmt_duration_ms(started.elapsed().as_millis())
        ));
        self.refresh_list();
        if let Some(h) = self.canvas.handle.hwnd() {
            unsafe {
                winapi::um::winuser::InvalidateRect(h as HWND, std::ptr::null(), 0);
            }
        }
    }

    fn refresh_list(&self) {
        self.lv.clear();
        let cur = *self.current.borrow();
        let nodes = self.nodes.borrow();
        if nodes.is_empty() {
            return;
        }
        let mut kids: Vec<&Node> = nodes[cur].children.iter().map(|i| &nodes[*i]).collect();
        kids.sort_by(|a, b| b.size.cmp(&a.size));
        let total = nodes[cur].size.max(1);
        for k in kids.iter().take(40) {
            self.lv.insert_items_row(
                None,
                &[
                    format!("{}{}", if k.is_dir { "📁 " } else { "" }, k.name),
                    format!("{} ({:.0}%)", util::fmt_size(k.size), k.size as f64 * 100.0 / total as f64),
                ],
            );
        }
    }

    fn descend(&self, idx: usize) {
        let is_dir = {
            let nodes = self.nodes.borrow();
            nodes.get(idx).map(|n| n.is_dir && !n.children.is_empty()).unwrap_or(false)
        };
        if is_dir {
            let cur = *self.current.borrow();
            self.stack.borrow_mut().push(cur);
            *self.current.borrow_mut() = idx;
            let p = self.nodes.borrow()[idx].path.clone();
            self.txt_path.set_text(&p.display().to_string());
            self.refresh_list();
            if let Some(h) = self.canvas.handle.hwnd() {
                unsafe {
                    winapi::um::winuser::InvalidateRect(h as HWND, std::ptr::null(), 0);
                }
            }
        } else {
            let p = self.nodes.borrow()[idx].path.clone();
            if p.exists() {
                util::reveal_in_explorer(&p);
            }
        }
    }

    fn go_back(&self) {
        if let Some(prev) = self.stack.borrow_mut().pop() {
            *self.current.borrow_mut() = prev;
            let p = self.nodes.borrow()[prev].path.clone();
            self.txt_path.set_text(&p.display().to_string());
            self.refresh_list();
            if let Some(h) = self.canvas.handle.hwnd() {
                unsafe {
                    winapi::um::winuser::InvalidateRect(h as HWND, std::ptr::null(), 0);
                }
            }
        }
    }

    fn paint(&self, hdc: HDC) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        if let Some(h) = self.canvas.handle.hwnd() {
            unsafe {
                GetClientRect(h as HWND, &mut rc);
            }
        }
        let w = rc.right;
        let h = rc.bottom;
        theme::fill(hdc, 0, 0, w, h, self.pal.bg);

        let nodes = self.nodes.borrow();
        if nodes.is_empty() {
            theme::text(hdc, "还没有数据，点击“扫描”开始。", 20, 20, w - 40, 30, self.pal.muted, &self.f_bold, ALIGN_LEFT | ALIGN_VCENTER);
            return;
        }
        let cur = *self.current.borrow();
        let node = &nodes[cur];
        let mut kids: Vec<(usize, u64)> = node
            .children
            .iter()
            .map(|i| (*i, if nodes[*i].size == 0 { 1 } else { nodes[*i].size }))
            .collect();
        kids.sort_by(|a, b| b.1.cmp(&a.1));

        let mut rects: Vec<(usize, (f32, f32, f32, f32))> = Vec::new();
        split_nodes(&kids, (0.0, 0.0, w as f32, h as f32), &mut rects);

        let hover = *self.hover.borrow();
        let mut hit_rects = Vec::new();
        for (idx, (x, y, ww, hh)) in rects {
            let r = RECT {
                left: x as i32 + 1,
                top: y as i32 + 1,
                right: (x + ww) as i32 - 1,
                bottom: (y + hh) as i32 - 1,
            };
            if r.right <= r.left || r.bottom <= r.top {
                continue;
            }
            let n = &nodes[idx];
            let is_hover = hover == Some(idx);
            let c = color_for(&n.name, n.is_dir, &self.pal, n.size);
            theme::fill_rect(hdc, &r, c);
            if is_hover {
                theme::stroke_round_rect(hdc, r.left, r.top, r.right - r.left, r.bottom - r.top, 2, self.pal.accent, 2);
            }
            if r.right - r.left > 70 && r.bottom - r.top > 34 {
                let label = shorten(&n.name, (r.right - r.left) / 8);
                let txt_c = if n.is_dir { self.pal.text } else { self.pal.text };
                theme::text(hdc, &label, r.left + 5, r.top + 3, r.right - r.left - 8, 18, txt_c, &self.f_small, ALIGN_LEFT);
                theme::text(
                    hdc,
                    &util::fmt_size(n.size),
                    r.left + 5,
                    r.top + 18,
                    r.right - r.left - 8,
                    16,
                    self.pal.muted,
                    &self.f_small,
                    ALIGN_LEFT,
                );
            }
            hit_rects.push((idx, r));
        }
        *self.rects.borrow_mut() = hit_rects;

        theme::text(
            hdc,
            &format!("{}  ·  {}  ·  点击方块进入下一层", node.path.display(), util::fmt_size(node.size)),
            8,
            h - 22,
            w - 16,
            18,
            self.pal.muted,
            &self.f_small,
            ALIGN_LEFT,
        );
    }

    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        for (idx, r) in self.rects.borrow().iter() {
            if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
                return Some(*idx);
            }
        }
        None
    }
}


fn shorten(s: &str, max_chars: i32) -> String {
    let max = max_chars.max(4) as usize;
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        let mut t: String = chars[..max.saturating_sub(1)].iter().collect();
        t.push('…');
        t
    }
}

pub fn run(start: Option<&str>) {
    if nwg::init().is_err() {
        return;
    }
    let app = Rc::new(DiskMap::build(start));

    let win_handle = app.window.handle.clone();
    let handler = {
        let app = app.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, evt_data, handle| match evt {
            nwg::Event::OnWindowClose => nwg::stop_thread_dispatch(),
            nwg::Event::OnButtonClick => {
                if handle == app.btn_scan.handle {
                    app.do_scan();
                } else if handle == app.btn_back.handle {
                    app.go_back();
                } else if handle == app.btn_open.handle {
                    if let Some(i) = app.lv.selected_item() {
                        let cur = *app.current.borrow();
                        let nodes = app.nodes.borrow();
                        let mut kids: Vec<&Node> = nodes[cur].children.iter().map(|k| &nodes[*k]).collect();
                        kids.sort_by(|a, b| b.size.cmp(&a.size));
                        if let Some(n) = kids.get(i) {
                            if n.path.exists() {
                                util::reveal_in_explorer(&n.path);
                            }
                        }
                    }
                }
            }
            nwg::Event::OnComboxBoxSelection => {
                if handle == app.combo_drive.handle {
                    if let Some(i) = app.combo_drive.selection() {
                        if let Some(d) = sys::drives().get(i) {
                            app.txt_path.set_text(&d.letter);
                            app.do_scan();
                        }
                    }
                }
            }
            nwg::Event::OnListViewDoubleClick => {
                if handle == app.lv.handle {
                    if let Some(i) = app.lv.selected_item() {
                        let cur = *app.current.borrow();
                        let idx = {
                            let nodes = app.nodes.borrow();
                            let mut kids: Vec<usize> = nodes[cur].children.clone();
                            kids.sort_by(|a, b| nodes[*b].size.cmp(&nodes[*a].size));
                            kids.get(i).copied()
                        };
                        if let Some(idx) = idx {
                            app.descend(idx);
                        }
                    }
                }
            }
            nwg::Event::OnPaint => {
                if handle == app.canvas.handle {
                    if let nwg::EventData::OnPaint(p) = evt_data {
                        let ps = p.begin_paint();
                        app.paint(ps.hdc);
                        p.end_paint(&ps);
                    }
                }
            }
            nwg::Event::OnMouseMove => {
                if handle == app.canvas.handle {
                    let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
                    let mut origin = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    unsafe {
                        winapi::um::winuser::GetCursorPos(&mut pt);
                        if let Some(h) = app.canvas.handle.hwnd() {
                            winapi::um::winuser::GetWindowRect(h as HWND, &mut origin);
                        }
                    }
                    let x = pt.x - origin.left;
                    let y = pt.y - origin.top;
                    let idx = app.hit(x, y);
                    if *app.hover.borrow() != idx {
                        *app.hover.borrow_mut() = idx;
                        if let Some(i) = idx {
                            let nodes = app.nodes.borrow();
                            if let Some(n) = nodes.get(i) {
                                app.lbl_status.set_text(&format!(
                                    "{}  ·  {}  ·  {}",
                                    n.path.display(),
                                    util::fmt_size(n.size),
                                    if n.is_dir { "文件夹（点击进入）" } else { "文件（点击定位）" }
                                ));
                            }
                        }
                        if let Some(h) = app.canvas.handle.hwnd() {
                            unsafe {
                                winapi::um::winuser::InvalidateRect(h as HWND, std::ptr::null(), 0);
                            }
                        }
                    }
                }
            }
            nwg::Event::OnMousePress(nwg::MousePressEvent::MousePressLeftUp) => {
                if handle == app.canvas.handle {
                    let mut pt = winapi::shared::windef::POINT { x: 0, y: 0 };
                    let mut origin = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    unsafe {
                        winapi::um::winuser::GetCursorPos(&mut pt);
                        if let Some(h) = app.canvas.handle.hwnd() {
                            winapi::um::winuser::GetWindowRect(h as HWND, &mut origin);
                        }
                    }
                    if let Some(i) = app.hit(pt.x - origin.left, pt.y - origin.top) {
                        app.descend(i);
                    }
                }
            }
            nwg::Event::OnResize => {
                if let Some(h) = app.window.handle.hwnd() {
                    let mut rc: RECT = unsafe { std::mem::zeroed() };
                    unsafe {
                        GetClientRect(h as HWND, &mut rc);
                    }
                    let w = rc.right - rc.left;
                    let hh = rc.bottom - rc.top;
                    app.canvas.set_size((w - 360) as u32, (hh - 130) as u32);
                    app.lv.set_position(w - 330, 56);
                    app.lv.set_size(310, (hh - 130) as u32);
                    app.lbl_status.set_position(14, hh - 34);
                }
            }
            _ => {}
        })
    };

    app.window.set_visible(true);
    app.do_scan();
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
}