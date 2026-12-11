//! 全盘搜索：优先使用 NTFS MFT（USN 日志）秒级枚举，失败时退化为并行遍历。
#![allow(dead_code)]

use crate::sys;
use crate::theme;
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified: String,
    pub is_dir: bool,
}

enum Msg {
    Hit(Hit),
    Status(String),
    Done { scanned: u64, ms: u128, engine: &'static str },
}

pub struct SearchApp {
    window: nwg::Window,
    txt_query: nwg::TextInput,
    btn_search: nwg::Button,
    btn_stop: nwg::Button,
    chk_dirs: nwg::CheckBox,
    cmb_scope: nwg::ComboBox<String>,
    lv: nwg::ListView,
    lbl_status: nwg::Label,
    timer: nwg::AnimationTimer,
    pal: theme::Palette,
    rx: RefCell<Option<Receiver<Msg>>>,
    cancel: RefCell<Option<Arc<AtomicBool>>>,
    total_hits: RefCell<usize>,
    paths: RefCell<Vec<String>>,
}

fn scope_roots() -> Vec<(String, Option<char>)> {
    let mut v = vec![("所有驱动器".to_string(), None)];
    for d in sys::drives() {
        if d.removable {
            continue;
        }
        v.push((format!("{}: {} ({})", d.letter, d.label, d.fs), Some(d.letter.chars().next().unwrap())));
    }
    v
}

impl SearchApp {
    pub fn build() -> SearchApp {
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
            .size((980, 680))
            .position((260, 140))
            .title("NovaShell 搜索")
            .flags(nwg::WindowFlags::MAIN_WINDOW | nwg::WindowFlags::RESIZABLE)
            .build(&mut window)
            .unwrap();

        let mut txt_query = nwg::TextInput::default();
        nwg::TextInput::builder()
            .text("")
            .parent(&window)
            .position((14, 14))
            .size((520, 30))
            .build(&mut txt_query)
            .unwrap();

        let scopes = scope_roots();
        let names: Vec<String> = scopes.iter().map(|s| s.0.clone()).collect();
        let mut cmb_scope = nwg::ComboBox::default();
        nwg::ComboBox::builder()
            .collection(names)
            .selected_index(Some(0))
            .parent(&window)
            .position((544, 15))
            .size((210, 200))
            .build(&mut cmb_scope)
            .unwrap();

        let mut btn_search = nwg::Button::default();
        nwg::Button::builder()
            .text("搜索")
            .parent(&window)
            .position((766, 14))
            .size((90, 30))
            .build(&mut btn_search)
            .unwrap();
        let mut btn_stop = nwg::Button::default();
        nwg::Button::builder()
            .text("停止")
            .parent(&window)
            .position((862, 14))
            .size((90, 30))
            .build(&mut btn_stop)
            .unwrap();

        let mut chk_dirs = nwg::CheckBox::default();
        nwg::CheckBox::builder()
            .text("同时搜索文件夹")
            .parent(&window)
            .position((14, 52))
            .size((180, 26))
            .check_state(nwg::CheckBoxState::Checked)
            .build(&mut chk_dirs)
            .unwrap();

        let mut lv = nwg::ListView::default();
        nwg::ListView::builder()
            .parent(&window)
            .position((14, 86))
            .size((940, 500))
            .list_style(nwg::ListViewStyle::Detailed)
            .ex_flags(nwg::ListViewExFlags::FULL_ROW_SELECT)
            .build(&mut lv)
            .unwrap();
        let cols: [(i32, nwg::ListViewColumnFlags, &str); 4] = [
            (240, nwg::ListViewColumnFlags::LEFT, "名称"),
            (470, nwg::ListViewColumnFlags::LEFT, "所在位置"),
            (90, nwg::ListViewColumnFlags::RIGHT, "大小"),
            (130, nwg::ListViewColumnFlags::LEFT, "修改时间"),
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
            .text("输入关键词后按回车，或点击“搜索”。")
            .parent(&window)
            .position((14, 596))
            .size((940, 24))
            .build(&mut lbl_status)
            .unwrap();

        let mut timer = nwg::AnimationTimer::default();
        let _ = nwg::AnimationTimer::builder()
            .parent(&window)
            .interval(std::time::Duration::from_millis(120))
            .active(true)
            .build(&mut timer);

        SearchApp {
            window,
            txt_query,
            btn_search,
            btn_stop,
            chk_dirs,
            cmb_scope,
            lv,
            lbl_status,
            timer,
            pal,
            rx: RefCell::new(None),
            cancel: RefCell::new(None),
            total_hits: RefCell::new(0),
            paths: RefCell::new(Vec::new()),
        }
    }

    fn start(&self) {
        let query = self.txt_query.text().trim().to_string();
        if query.is_empty() {
            self.lbl_status.set_text("请输入要搜索的名称。");
            return;
        }
        self.stop();

        let scopes = scope_roots();
        let idx = self.cmb_scope.selection().unwrap_or(0);
        let root_letter = scopes.get(idx).and_then(|s| s.1);
        let include_dirs = self.chk_dirs.check_state() == nwg::CheckBoxState::Checked;

        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        *self.rx.borrow_mut() = Some(rx);
        *self.cancel.borrow_mut() = Some(cancel.clone());
        *self.total_hits.borrow_mut() = 0;
        self.paths.borrow_mut().clear();
        self.lv.clear();
        self.lbl_status.set_text("正在搜索…");

        let q = query.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let mut scanned = 0u64;
            let mut engine = "并行遍历";

            if util::is_elevated() {
                let letters: Vec<char> = match root_letter {
                    Some(c) => vec![c],
                    None => sys::drives()
                        .iter()
                        .filter(|d| !d.removable && d.fs.eq_ignore_ascii_case("NTFS"))
                        .map(|d| d.letter.chars().next().unwrap())
                        .collect(),
                };
                let mut ok = false;
                for l in letters {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let _ = tx.send(Msg::Status(format!("正在读取 {}: 的 MFT 索引…", l)));
                    if let Some((hits, count)) = usn_search(l, &q, include_dirs, &cancel, &tx) {
                        scanned += count;
                        for h in hits {
                            let _ = tx.send(Msg::Hit(h));
                        }
                        ok = true;
                        engine = "NTFS MFT";
                    }
                }
                if ok {
                    let _ = tx.send(Msg::Done { scanned, ms: started.elapsed().as_millis(), engine });
                    return;
                }
            }

            let roots: Vec<PathBuf> = match root_letter {
                Some(c) => vec![PathBuf::from(format!("{}:\\", c))],
                None => sys::drives()
                    .iter()
                    .filter(|d| !d.removable)
                    .map(|d| PathBuf::from(format!("{}:\\", d.letter)))
                    .collect(),
            };
            scanned = walk_search(roots, &q, include_dirs, &cancel, &tx);
            let _ = tx.send(Msg::Done { scanned, ms: started.elapsed().as_millis(), engine });
        });
    }

    fn stop(&self) {
        if let Some(c) = self.cancel.borrow().as_ref() {
            c.store(true, Ordering::Relaxed);
        }
    }

    fn pump(&self) {
        let mut finished = false;
        if let Some(rx) = self.rx.borrow().as_ref() {
            let mut added = 0;
            for _ in 0..400 {
                match rx.try_recv() {
                    Ok(Msg::Hit(h)) => {
                        let name = h.name.clone();
                        let dir = Path::new(&h.path)
                            .parent()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default();
                        let size = if h.is_dir { "<文件夹>".to_string() } else { util::fmt_size(h.size) };
                        self.lv.insert_items_row(None, &[name, dir, size, h.modified.clone()]);
                        self.paths.borrow_mut().push(h.path.clone());
                        *self.total_hits.borrow_mut() += 1;
                        added += 1;
                        if added >= 400 {
                            break;
                        }
                    }
                    Ok(Msg::Status(s)) => {
                        self.lbl_status.set_text(&s);
                    }
                    Ok(Msg::Done { scanned, ms, engine }) => {
                        self.lbl_status.set_text(&format!(
                            "完成：{} 条结果，扫描 {} 个对象，用时 {}（引擎：{}）",
                            util::fmt_count(*self.total_hits.borrow()),
                            util::fmt_count(scanned as usize),
                            util::fmt_duration_ms(ms),
                            engine
                        ));
                        finished = true;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
            if added > 0 && !finished {
                self.lbl_status.set_text(&format!(
                    "已找到 {} 条…（仍在扫描）",
                    util::fmt_count(*self.total_hits.borrow())
                ));
            }
        }
        if finished {
            *self.rx.borrow_mut() = None;
        }
    }

    fn open_selected(&self) {
        if let Some(i) = self.lv.selected_item() {
            let p = self.paths.borrow().get(i).cloned();
            if let Some(p) = p {
                let path = Path::new(&p);
                if path.exists() {
                    util::open_path(path);
                } else {
                    util::error_box("文件不存在", &format!("{} 可能已被移动或删除。", p));
                }
            }
        }
    }

    fn reveal_selected(&self) {
        if let Some(i) = self.lv.selected_item() {
            let p = self.paths.borrow().get(i).cloned();
            if let Some(p) = p {
                util::reveal_in_explorer(Path::new(&p));
            }
        }
    }
}

// ---------------------------------------------------------------- 并行遍历

fn walk_search(
    roots: Vec<PathBuf>,
    query: &str,
    include_dirs: bool,
    cancel: &Arc<AtomicBool>,
    tx: &Sender<Msg>,
) -> u64 {
    let q = query.to_lowercase();
    let pending = Arc::new(AtomicUsize::new(roots.len()));
    let stack: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(roots));
    let scanned = Arc::new(AtomicUsize::new(0));
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);

    let mut handles = Vec::new();
    for _ in 0..threads {
        let stack = stack.clone();
        let pending = pending.clone();
        let scanned = scanned.clone();
        let cancel = cancel.clone();
        let tx = tx.clone();
        let q = q.clone();
        handles.push(std::thread::spawn(move || {
            loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let next = {
                    let mut s = stack.lock().unwrap();
                    s.pop()
                };
                let dir = match next {
                    Some(d) => d,
                    None => {
                        if pending.load(Ordering::Relaxed) == 0 {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(3));
                        continue;
                    }
                };
                let rd = match std::fs::read_dir(&dir) {
                    Ok(r) => r,
                    Err(_) => {
                        pending.fetch_sub(1, Ordering::Relaxed);
                        continue;
                    }
                };
                let mut children: Vec<PathBuf> = Vec::new();
                for e in rd.flatten() {
                    let p = e.path();
                    let name = e.file_name().to_string_lossy().to_string();
                    scanned.fetch_add(1, Ordering::Relaxed);
                    let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    if name.to_lowercase().contains(&q) && (include_dirs || !is_dir) {
                        let meta = e.metadata().ok();
                        let (size, modified) = match meta {
                            Some(m) => (
                                if is_dir { 0 } else { m.len() },
                                util::file_time_str(&m),
                            ),
                            None => (0, String::new()),
                        };
                        let _ = tx.send(Msg::Hit(Hit {
                            name,
                            path: p.to_string_lossy().to_string(),
                            size,
                            modified,
                            is_dir,
                        }));
                    }
                    if is_dir {
                        children.push(p);
                    }
                }
                if !children.is_empty() {
                    pending.fetch_add(children.len(), Ordering::Relaxed);
                    let mut s = stack.lock().unwrap();
                    s.extend(children);
                }
                pending.fetch_sub(1, Ordering::Relaxed);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    scanned.load(Ordering::Relaxed) as u64
}

// ---------------------------------------------------------------- NTFS MFT

const FSCTL_ENUM_USN_DATA: u32 = 0x0009_00B3;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

#[repr(C)]
struct MftEnumData {
    start_frn: u64,
    low_usn: i64,
    high_usn: i64,
}

fn parse_usn_record(buf: &[u8], base: &mut HashMap<u64, (u64, String, u32)>) -> bool {
    if buf.len() < 8 {
        return false;
    }
    let rec_len = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if rec_len < 60 || rec_len > buf.len() {
        return false;
    }
    let major = u16::from_le_bytes([buf[4], buf[5]]);
    if major != 2 {
        return true; // v3/v4 暂不解析，跳过
    }
    let frn = u64::from_le_bytes(buf[8..16].try_into().unwrap_or([0; 8]));
    let parent = u64::from_le_bytes(buf[16..24].try_into().unwrap_or([0; 8]));
    let attrs = u32::from_le_bytes(buf[52..56].try_into().unwrap_or([0; 4]));
    let name_len = u16::from_le_bytes([buf[56], buf[57]]) as usize;
    let name_off = u16::from_le_bytes([buf[58], buf[59]]) as usize;
    if name_off + name_len > rec_len || name_len == 0 {
        return true;
    }
    let name_u16: Vec<u16> = buf[name_off..name_off + name_len]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let name = String::from_utf16_lossy(&name_u16);
    base.insert(frn, (parent, name, attrs));
    true
}

fn build_path(frn: u64, map: &HashMap<u64, (u64, String, u32)>, cache: &mut HashMap<u64, String>, depth: u32) -> String {
    if let Some(p) = cache.get(&frn) {
        return p.clone();
    }
    if depth > 64 {
        return String::new();
    }
    let (parent, name, _attrs) = match map.get(&frn) {
        Some(v) => v.clone(),
        None => return String::new(),
    };
    if frn == 5 || parent == frn {
        let p = format!("{}\\", name);
        cache.insert(frn, p.clone());
        return p;
    }
    let parent_path = build_path(parent, map, cache, depth + 1);
    let p = format!("{}{}", parent_path, name);
    cache.insert(frn, p.clone());
    p
}

fn usn_search(
    letter: char,
    query: &str,
    include_dirs: bool,
    cancel: &Arc<AtomicBool>,
    tx: &Sender<Msg>,
) -> Option<(Vec<Hit>, u64)> {
    use winapi::um::fileapi::{CreateFileW, OPEN_EXISTING};
    use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
    use winapi::um::ioapiset::DeviceIoControl;
    use winapi::um::winnt::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ};

    let volume = format!("\\\\.\\{}:", letter);
    let path_w = util::wide(&volume);
    let handle = unsafe {
        CreateFileW(
            path_w.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return None;
    }

    let mut map: HashMap<u64, (u64, String, u32)> = HashMap::with_capacity(200_000);
    let mut med = MftEnumData { start_frn: 0, low_usn: 0, high_usn: i64::MAX };
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;

    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut bytes: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_ENUM_USN_DATA,
                &mut med as *mut _ as *mut _,
                std::mem::size_of::<MftEnumData>() as u32,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut bytes,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || bytes <= 8 {
            break;
        }
        let next = u64::from_le_bytes(buf[0..8].try_into().unwrap_or([0; 8]));
        let mut off = 8usize;
        while off + 60 <= bytes as usize {
            let rec_len = u32::from_le_bytes([
                buf[off],
                buf[off + 1],
                buf[off + 2],
                buf[off + 3],
            ]) as usize;
            if rec_len == 0 || off + rec_len > bytes as usize {
                break;
            }
            parse_usn_record(&buf[off..off + rec_len], &mut map);
            total += 1;
            off += rec_len;
        }
        if next == med.start_frn {
            break;
        }
        med.start_frn = next;
        if map.len() > 3_000_000 {
            break;
        }
        if total % 50_000 < 500 {
            let _ = tx.send(Msg::Status(format!(
                "正在读取 {}: 的 MFT 索引… 已解析 {} 条记录",
                letter,
                util::fmt_count(total as usize)
            )));
        }
    }
    unsafe {
        CloseHandle(handle);
    }
    if map.is_empty() {
        return None;
    }
    let _ = tx.send(Msg::Status(format!(
        "MFT 索引完成（{} 条），正在匹配…",
        util::fmt_count(map.len())
    )));

    let q = query.to_lowercase();
    let mut cache: HashMap<u64, String> = HashMap::new();
    let mut hits = Vec::new();
    let root_prefix = format!("{}:\\", letter);
    for (frn, (_parent, name, attrs)) in map.iter() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
        if is_dir && !include_dirs {
            continue;
        }
        if !name.to_lowercase().contains(&q) {
            continue;
        }
        if name.starts_with('$') {
            continue;
        }
        let full = build_path(*frn, &map, &mut cache, 0);
        if full.is_empty() {
            continue;
        }
        let full = if full.starts_with("\\\\") || full.starts_with(&root_prefix) {
            full
        } else {
            format!("{}{}", root_prefix, full)
        };
        if full.len() < 4 {
            continue;
        }
        let size = if is_dir {
            0
        } else {
            std::fs::metadata(&full).map(|m| m.len()).unwrap_or(0)
        };
        let modified = std::fs::metadata(&full)
            .map(|m| util::file_time_str(&m))
            .unwrap_or_default();
        hits.push(Hit { name: name.clone(), path: full, size, modified, is_dir });
        if hits.len() >= 20_000 {
            break;
        }
    }
    Some((hits, total))
}

// ---------------------------------------------------------------- 入口

pub fn run(_arg: Option<&str>) {
    if nwg::init().is_err() {
        return;
    }
    let app = Rc::new(SearchApp::build());

    let win_handle = app.window.handle.clone();
    let handler = {
        let app = app.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, evt_data, handle| match evt {
            nwg::Event::OnWindowClose => {
                app.stop();
                nwg::stop_thread_dispatch();
            }
            nwg::Event::OnButtonClick => {
                if handle == app.btn_search.handle {
                    app.start();
                } else if handle == app.btn_stop.handle {
                    app.stop();
                    app.lbl_status.set_text("已停止。");
                }
            }
            nwg::Event::OnKeyPress => {
                if handle == app.txt_query.handle {
                    if let nwg::EventData::OnKey(k) = evt_data {
                        if k == nwg::keys::RETURN {
                            app.start();
                        }
                    }
                }
            }
            nwg::Event::OnTimerTick => {
                if handle == app.timer.handle {
                    app.pump();
                }
            }
            nwg::Event::OnListViewDoubleClick => {
                if handle == app.lv.handle {
                    app.open_selected();
                }
            }
            nwg::Event::OnKeyPress => {
                if handle == app.lv.handle {
                    if let nwg::EventData::OnKey(k) = evt_data {
                        if k == nwg::keys::RETURN {
                            app.open_selected();
                        }
                    }
                }
            }
            nwg::Event::OnResize => {
                if let Some(h) = app.window.handle.hwnd() {
                    let mut rc: winapi::shared::windef::RECT = unsafe { std::mem::zeroed() };
                    unsafe {
                        winapi::um::winuser::GetClientRect(h as winapi::shared::windef::HWND, &mut rc);
                    }
                    let w = (rc.right - rc.left) as u32;
                    let hh = (rc.bottom - rc.top) as u32;
                    app.lv.set_size(w.saturating_sub(40), hh.saturating_sub(180));
                    app.lbl_status.set_position(14, hh as i32 - 46);
                    app.txt_query.set_size(w.saturating_sub(460), 30);
                    app.cmb_scope.set_position(w as i32 - 436, 15);
                    app.btn_search.set_position(w as i32 - 214, 14);
                    app.btn_stop.set_position(w as i32 - 118, 14);
                }
            }
            _ => {}
        })
    };

    app.window.set_visible(true);
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    let _ = app.pal;
}